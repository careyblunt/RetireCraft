//! Start's Rename, Duplicate and Delete of a household (docs/07 §11.8 item 2, #390), each through its operation (§9.2,
//! C2), so the CLI and MCP do the same.
//!
//! - **Rename** is an edit (`rename_household`): the session's copy changes, the journal takes it, so Undo takes it
//!   back, and Save writes it. A household that is not open says it now has an unsaved change.
//! - **Duplicate** (`duplicate_household`) writes the copy at once, under the name asked for, with the household's
//!   unsaved changes, which the question says.
//! - **Delete** previews through `delete_household` without `confirm`, and the question shows the preview: the name,
//!   the unsaved changes (which then need `discard_unsaved`, asked for in words), a file that does not read, and that
//!   the file goes to the trash folder. Confirming deletes it and says each warning the operation gives (rule 15).
//!   Deleting the open household closes it, and Start shows.
//!
//! None of them is offered in the what-if mode, which says why (§11.8, C4).

use super::super::errors::error_text;
use super::super::results::{OpWarning, read};
use super::super::start::why;
use super::{ShellModel, ToastKind, View};
use crate::i18n::{tr, tr_text, trf};
use retirecraft_ops::households;
use serde::Deserialize;
use serde_json::{Value, json};

/// What Start does to a household.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manage {
    /// Give it a new name.
    Rename,
    /// Copy it under a new name.
    Duplicate,
    /// Move its file to the trash folder.
    Delete,
}

/// The answer to Start's question about a household.
#[derive(Clone, Debug, PartialEq)]
pub enum ManageAnswer {
    /// Rename it to this name.
    Rename(String),
    /// Copy it under this name.
    Duplicate(String),
    /// Delete it; with `discard_unsaved`, losing its unsaved changes.
    Delete {
        /// The user chose to lose the household's unsaved changes.
        discard_unsaved: bool,
    },
    /// Do nothing.
    Cancel,
}

/// Start's question about one household, while it waits for an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Managing {
    /// Counts the questions asked, so each opens afresh.
    pub serial: u64,
    /// The household's id.
    pub household: String,
    /// Its name; for a file that does not read, the file's name.
    pub name: String,
    /// What is asked.
    pub asking: Asking,
    /// Why the last answer was refused, in words, while the question stays open for another.
    pub refused: Option<String>,
}

/// What Start asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Asking {
    /// The new name.
    Rename,
    /// The copy's name; `unsaved` says the household's unsaved changes are copied with it.
    Duplicate {
        /// The household has changes in this session that are not saved.
        unsaved: bool,
    },
    /// Whether to delete it, after the preview.
    Delete(DeletePreview),
}

/// What `delete_household`'s preview said.
#[derive(Clone, Debug, PartialEq)]
pub struct DeletePreview {
    /// The household has changes in this session that are not saved: deleting it needs `discard_unsaved`.
    pub unsaved: bool,
    /// It is the household open now.
    pub open: bool,
    /// Why its file does not read as a household, in words; `None` for a file that reads.
    pub unreadable: Option<String>,
    /// The preview's other warnings, each in words with its code.
    pub warnings: Vec<String>,
}

/// `delete_household`'s preview, read for what the question shows.
#[derive(Deserialize)]
struct Previewed {
    delete: Deleting,
    unsaved_changes: bool,
    #[serde(default)]
    current_unreadable: Option<Unreadable>,
    #[serde(default)]
    warnings: Vec<OpWarning>,
}

#[derive(Deserialize)]
struct Deleting {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct Unreadable {
    code: String,
}

/// A result's warnings, read alone.
#[derive(Deserialize)]
struct Warned {
    #[serde(default)]
    warnings: Vec<OpWarning>,
}

/// The preview's warnings that its own lines already say: the unsaved changes and the file that does not read.
const SAID_BY_THE_PREVIEW: [&str; 2] = ["unsaved_changes", "household_unreadable"];

/// A warning in words, with its code.
fn warning_text(warning: &OpWarning) -> String {
    let message = match warning.code.as_str() {
        "history_not_trashed" => tr(
            "The household was deleted, but its snapshots could not be moved to the trash folder. They are still in the data folder.",
        )
        .to_owned(),
        _ => tr_text(&warning.message),
    };
    trf("{message} ({code})", &[("message", &message), ("code", &warning.code)])
}

/// The warnings of a result, read alone; none when it has none.
fn warnings_of(result: &Value) -> Vec<OpWarning> {
    read::<Warned>(result.clone()).map(|w| w.warnings).unwrap_or_default()
}

impl ShellModel {
    /// Start's question about a household, while it waits.
    pub fn managing(&self) -> Option<&Managing> {
        self.managing.as_ref()
    }

    /// Why Start offers no Rename, Duplicate or Delete now; `None` when it does.
    pub fn manage_refusal(&self) -> Option<&'static str> {
        self.what_if().then(|| {
            tr("Renaming, duplicating and deleting households are not offered in what-if mode. Keep or discard the what-if edits first.")
        })
    }

    /// Asks about `what` of the household `id` of Start's list. A delete previews first, and a preview refused is
    /// said, with nothing asked.
    pub(super) fn ask_manage(&mut self, what: Manage, id: &str) {
        if let Some(why) = self.manage_refusal() {
            self.toast(why.to_owned(), ToastKind::Error);
            return;
        }
        let row = self.start_rows().ok().and_then(|rows| rows.into_iter().find(|row| row.id == id));
        let Some(row) = row.filter(|row| if what == Manage::Delete { row.deletes() } else { row.renames() }) else {
            let text = trf("{household} is not in the list of households, so nothing was done.", &[("household", id)]);
            self.toast(text, ToastKind::Error);
            return;
        };
        let asking = match what {
            Manage::Rename => Asking::Rename,
            Manage::Duplicate => Asking::Duplicate { unsaved: row.unsaved },
            Manage::Delete => {
                let previewed =
                    retirecraft_ops::call(&self.session, households::DELETE_HOUSEHOLD, json!({ "household": id }))
                        .and_then(read::<Previewed>);
                let previewed = match previewed {
                    Ok(previewed) => previewed,
                    Err(error) => {
                        self.error(&error);
                        return;
                    }
                };
                let unreadable = previewed
                    .current_unreadable
                    .map(|u| trf("{message} ({code})", &[("message", why(&u.code)), ("code", &u.code)]));
                let warnings = previewed
                    .warnings
                    .iter()
                    .filter(|w| !SAID_BY_THE_PREVIEW.contains(&w.code.as_str()))
                    .map(warning_text)
                    .collect();
                let name = previewed.delete.name.unwrap_or_else(|| row.name.clone());
                let preview = DeletePreview {
                    unsaved: previewed.unsaved_changes,
                    open: self.household() == Some(id),
                    unreadable,
                    warnings,
                };
                self.asked += 1;
                self.managing = Some(Managing {
                    serial: self.asked,
                    household: id.to_owned(),
                    name,
                    asking: Asking::Delete(preview),
                    refused: None,
                });
                return;
            }
        };
        self.asked += 1;
        self.managing =
            Some(Managing { serial: self.asked, household: id.to_owned(), name: row.name, asking, refused: None });
    }

    /// Carries out the answer to Start's question. A rename or a copy the operation refuses keeps the question open,
    /// saying why; a delete refused is said and the question closes.
    pub(super) fn answer_manage(&mut self, answer: ManageAnswer) {
        let Some(managing) = self.managing.take() else { return };
        if answer != ManageAnswer::Cancel
            && let Some(why) = self.manage_refusal()
        {
            self.toast(why.to_owned(), ToastKind::Error);
            return;
        }
        match (answer, &managing.asking) {
            (ManageAnswer::Rename(name), Asking::Rename) => self.rename(managing, &name),
            (ManageAnswer::Duplicate(name), Asking::Duplicate { unsaved }) => {
                let unsaved = *unsaved;
                self.duplicate(managing, &name, unsaved);
            }
            (ManageAnswer::Delete { discard_unsaved }, Asking::Delete(preview)) => {
                let open = preview.open;
                self.delete(&managing, discard_unsaved, open);
            }
            // Cancel, or an answer to another question: nothing is done.
            _ => {}
        }
    }

    fn rename(&mut self, mut managing: Managing, name: &str) {
        let id = managing.household.clone();
        let args = json!({ "household": id, "name": name });
        match retirecraft_ops::call(&self.session, households::RENAME_HOUSEHOLD, args) {
            Ok(result) => {
                let new = result.get("name").and_then(Value::as_str).unwrap_or(name).to_owned();
                let names = [("household", managing.name.as_str()), ("name", new.as_str())];
                if self.household() == Some(id.as_str()) {
                    // The open household's edit: its warnings are kept and said as any edit's are.
                    self.changed();
                    let (_, fresh) = self.edit_warnings(&result);
                    self.announce_warnings(&fresh);
                    self.toast(trf("Renamed {household} to {name}. Undo takes it back.", &names), ToastKind::Done);
                } else {
                    self.toast(
                        trf(
                            "Renamed {household} to {name}. It is not open, and now has an unsaved change: Save writes it, and Undo takes it back.",
                            &names,
                        ),
                        ToastKind::Done,
                    );
                    for warning in warnings_of(&result) {
                        self.toast(warning_text(&warning), ToastKind::Error);
                    }
                }
            }
            Err(error) => {
                managing.refused = Some(error_text(&error));
                self.managing = Some(managing);
            }
        }
    }

    fn duplicate(&mut self, mut managing: Managing, name: &str, unsaved: bool) {
        let args = json!({ "household": managing.household, "name": name });
        match retirecraft_ops::call(&self.session, households::DUPLICATE_HOUSEHOLD, args) {
            Ok(result) => {
                let new = result.get("name").and_then(Value::as_str).unwrap_or(name).to_owned();
                let names = [("household", managing.name.as_str()), ("name", new.as_str())];
                let text = if unsaved {
                    trf(
                        "Made {name}, a copy of {household}. Its unsaved changes were copied too, and the copy is saved.",
                        &names,
                    )
                } else {
                    trf("Made {name}, a copy of {household}.", &names)
                };
                self.toast(text, ToastKind::Done);
                for warning in warnings_of(&result) {
                    self.toast(warning_text(&warning), ToastKind::Error);
                }
            }
            Err(error) => {
                managing.refused = Some(error_text(&error));
                self.managing = Some(managing);
            }
        }
    }

    fn delete(&mut self, managing: &Managing, discard_unsaved: bool, open: bool) {
        let args = json!({ "household": managing.household, "confirm": true, "discard_unsaved": discard_unsaved });
        let result = match retirecraft_ops::call(&self.session, households::DELETE_HOUSEHOLD, args) {
            Ok(result) => result,
            Err(error) => {
                self.error(&error);
                return;
            }
        };
        let name = [("household", managing.name.as_str())];
        if open && self.household() == Some(managing.household.as_str()) {
            // The session holds nothing of it now. The preview's `next` names no household to open, so none is: the
            // household closes, and Start shows.
            self.forget_open();
            self.open = None;
            self.scenario = None;
            self.generation += 1;
            self.view = View::Start;
            let text = trf(
                "Deleted {household}, which was open, so no household is open now. Its file is in the trash folder.",
                &name,
            );
            self.toast(text, ToastKind::Done);
        } else {
            self.toast(trf("Deleted {household}. Its file is in the trash folder.", &name), ToastKind::Done);
        }
        // Never dropped: a delete that left the snapshots behind says so, and stays until dismissed (rule 15).
        for warning in warnings_of(&result) {
            self.toast(warning_text(&warning), ToastKind::Error);
        }
    }
}
