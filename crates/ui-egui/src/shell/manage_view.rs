//! Start's questions about renaming, duplicating and deleting a household (docs/07 §11.8 item 2, #390): modal dialogs
//! that hold the focus while they wait, close on Escape, and say each thing the operation's preview said in words.

use super::model::{Asking, DeletePreview, ManageAnswer, Managing};
use crate::i18n::{tr, trf};
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, PromptChoice, StandardPrompt};
use craft::ui::display::Text;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Label;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::text::TextField;

/// The name a question starts with: the household's own for a rename, and for a copy, the household's with "(copy)".
pub fn first_name(managing: &Managing) -> String {
    match managing.asking {
        Asking::Duplicate { .. } => trf("{household} (copy)", &[("household", &managing.name)]),
        _ => managing.name.clone(),
    }
}

/// The question for `managing`, with `typed` the name typed so far for a rename or a copy. `Some` once answered.
pub fn question(ui: &mut Ui, managing: &Managing, typed: &mut String) -> Option<ManageAnswer> {
    // Each question gets a place of its own, so it opens afresh whatever became of the one before.
    ui.push_id((std::any::TypeId::of::<Managing>(), managing.serial), |ui| match &managing.asking {
        Asking::Delete(preview) => delete_question(ui, managing, preview),
        Asking::Rename | Asking::Duplicate { .. } => name_question(ui, managing, typed),
    })
    .inner
}

/// The delete question (§11.8): the name, whether it has unsaved changes, a file that does not read, and that the file
/// goes to the trash folder. With unsaved changes the button says in words that they are lost, and answers with
/// `discard_unsaved`. Escape and Enter keep it: deleting takes a deliberate choice.
fn delete_question(ui: &mut Ui, managing: &Managing, preview: &DeletePreview) -> Option<ManageAnswer> {
    let household = [("household", managing.name.as_str())];
    let mut lines: Vec<Label> = Vec::new();
    lines.push(
        if preview.unsaved {
            trf("{household} has changes in this session that are not saved. Deleting it loses them.", &household)
        } else {
            trf("{household} has no unsaved changes.", &household)
        }
        .into(),
    );
    if let Some(unreadable) = &preview.unreadable {
        lines.push(
            trf(
                "Its file can't be read as a household: {reason} The whole file goes to the trash folder as it is.",
                &[("reason", unreadable)],
            )
            .into(),
        );
    }
    lines.push(
        tr("Its file goes to the trash folder in the data folder, with its snapshots. Undo does not bring it back.")
            .into(),
    );
    if preview.open {
        lines.push(tr("It is open now: it closes, and no household is open afterwards.").into());
    }
    lines.extend(preview.warnings.iter().map(|w| Label::from(w.clone())));
    let proceed = if preview.unsaved { tr("Delete and lose the changes") } else { tr("Delete") };
    let shown = StandardPrompt::custom(trf("Delete {household}?", &household))
        .title(tr("Delete household"))
        .lines(lines)
        .button(PromptChoice::Proceed, proceed.to_owned())
        .button(PromptChoice::Cancel, tr("Keep it"))
        .default_choice(PromptChoice::Cancel)
        .show(ui);
    shown.answer.map(|answer| match answer.choice {
        PromptChoice::Proceed => ManageAnswer::Delete { discard_unsaved: preview.unsaved },
        _ => ManageAnswer::Cancel,
    })
}

/// The rename or duplicate question: the name, with what the answer does, and why the last name was refused. Its OK
/// stays open, so a name the operation refuses is said here and can be typed again; the question closes when the
/// model has done it.
fn name_question(ui: &mut Ui, managing: &Managing, typed: &mut String) -> Option<ManageAnswer> {
    let household = [("household", managing.name.as_str())];
    let (title, accept, line) = match managing.asking {
        Asking::Duplicate { unsaved: true } => (
            trf("Duplicate {household}", &household),
            tr("Duplicate"),
            trf("{household} has unsaved changes: the copy has them too. The copy is saved at once.", &household),
        ),
        Asking::Duplicate { unsaved: false } => (
            trf("Duplicate {household}", &household),
            tr("Duplicate"),
            tr("The copy is saved at once, and has any unsaved changes the household has.").to_owned(),
        ),
        _ => (
            trf("Rename {household}", &household),
            tr("Rename"),
            tr("The new name is a change like any other: Save writes it, and Undo takes it back.").to_owned(),
        ),
    };
    let buttons = [
        FooterButton::new(tr("Cancel"), DialogRole::Cancel),
        FooterButton::new(accept, DialogRole::Accept).stays_open(true),
    ];
    let mut open = true;
    let refused = managing.refused.clone();
    let shown =
        Dialog::prompt(title).opened(Bind::bound(&mut open)).buttons(buttons).close_on_enter(true).show(ui, |ui, _| {
            Text::new(line.clone()).show(ui);
            TextField::new(tr("Name"), Bind::bound(&mut *typed)).show(ui);
            if let Some(refused) = &refused {
                Notice::new(Tone::Bad, refused.clone()).show(ui);
            }
        });
    let output = shown.output;
    if output.picked == Some(1) {
        let name = typed.clone();
        return Some(match managing.asking {
            Asking::Duplicate { .. } => ManageAnswer::Duplicate(name),
            _ => ManageAnswer::Rename(name),
        });
    }
    output.closed.map(|_| ManageAnswer::Cancel)
}
