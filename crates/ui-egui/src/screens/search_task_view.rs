//! The "Change the sustainable spending search" task screen (docs/ui-style-guide.md §4, docs/07 §7.10, #503), in the
//! Spending screen's place: the share of simulated paths and the spending the search scales, then one confirm that
//! searches again with them. It reads the [`SpendingModel`] and turns what the user does into [`SpendingIntent`]s. It
//! changes nothing itself.
//!
//! Both settings are plain fields here, not an "Advanced" fold as they were on the screen (docs/ui-style-guide.md §5):
//! the hub asks neither, and the task exists only to ask them, so a fold inside it would hide all it holds.

use super::fields::{Buffers, Number, NumberInput, choice, field_key, form, number_field_at, reading_notices};
use super::search_task::{
    LEAST_SHARE, MOST_SHARE, SearchDraft, SearchField, SearchIntent, SearchTask, search_tile_status,
};
use super::spending::{SpendingIntent, SpendingModel};
use super::spending_run::{Scope, Settings};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords};
use crate::format::percent;
use crate::i18n::{tr, trf};
use crate::outline::SUBSECTION_LEVEL;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Show as _};
use craft::ui::notices::Notice;

/// The icon of the tile: a search. Not `adjustments`, which is the rail's Preferences icon.
const ICON: IconId = IconId::new("search");

/// The mark the task's field keys start with, before the serial of its opening: no other key of the screen starts with
/// it (the rule's fields use `!`, the expense task `$`, the charts `#` and `%`).
const MARK: &str = "?";

/// The task's title, which its tile's button is named by.
pub(super) fn title() -> &'static str {
    tr("Change the sustainable spending search")
}

/// What the view keeps of the task between passes: its frame, and the share's field as it was last drawn.
#[derive(Debug, Default)]
pub(super) struct SearchView {
    /// The frame of the task screen: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// The share's field, as the last pass drew it: while it has the focus, what is typed in it is the user's.
    share: Option<Id>,
}

/// Whether the focus is in the field `field` as the last pass drew it: on its edit, or on the control drawn over it.
fn editing(ctx: &Context, field: Option<Id>) -> bool {
    let Some(area) = field.and_then(|id| ctx.read_response(id)).map(|r| r.rect) else { return false };
    ctx.memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|r| area.intersect(r.rect).area() > 0.0)
}

/// The key prefix the task's fields keep what is typed under: one per opening, so a task opened again never shows what
/// was typed in the one before.
fn prefix(task: &SearchTask) -> String {
    format!("{MARK}{}", task.serial())
}

/// The task open, by the key prefix of its fields.
pub(super) fn open_prefix(model: &SpendingModel) -> Option<String> {
    model.search_task().map(prefix)
}

/// The "Change the sustainable spending search" tile (docs/ui-style-guide.md §3): its status says the run's
/// `settings`, with `default` the share the last result was searched at when none is set.
pub(super) fn tile(settings: Settings, default: Option<f64>) -> TaskTile {
    TaskTile {
        icon: ICON,
        title: title().to_owned(),
        description: tr(
            "Sets the share of simulated paths the sustainable spending is to reach, and the spending it scales.",
        )
        .to_owned(),
        status: search_tile_status(settings, default),
    }
}

/// The spending the search may scale.
fn scope_entries() -> Vec<Entry<Scope>> {
    vec![
        Entry::new(Scope::All, tr("All expenses")),
        Entry::new(Scope::DiscretionaryOnly, tr("Discretionary expenses only")),
    ]
}

/// The task screen, in the hub's place: what it asks goes into `intents`. `default` is the share the last result was
/// searched at when none is set, which the share's field shows until one is typed.
pub(super) fn page(
    ui: &mut Ui,
    model: &SpendingModel,
    buffers: &mut Buffers,
    view: &mut SearchView,
    task: &SearchTask,
    default: Option<f64>,
    intents: &mut Vec<SpendingIntent>,
) -> FrameDrawn {
    let words = TaskWords {
        heading: tr("Spending: change the sustainable spending search").to_owned(),
        back: trf("Back to {hub}", &[("hub", tr("Spending"))]),
        confirm: tr("Search again with these settings").to_owned(),
    };
    let mut asked = None;
    let SearchView { frame, share } = view;
    let drawn = frame.show(ui, &words, |ui| {
        if let Some(reading) = model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(why) = &task.kept {
            Notice::new(Tone::Info, why.clone()).show(ui);
        }
        if let Some(problem) = model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        if let Some(why) = task.problem(SearchField::Whole) {
            Notice::new(Tone::Warn, why.to_owned()).show(ui);
        }
        let key = field_key(&prefix(task), 1);
        let draft = task.draft;
        // A share no result had said when the field was first drawn shows once one lands, while nothing is typed and
        // the field is not being typed in: what is typed is never replaced.
        let editing = editing(ui.ctx(), *share);
        if draft.rate.is_none() && default.is_some() && !editing {
            buffers.refill_empty_number(&key);
        }
        // A refused confirm is said beside the share, until it is answered.
        if let Some(why) = task.problem(SearchField::Rate)
            && buffers.alert_of(&key).is_none()
        {
            buffers.alert(&key, why.to_owned());
        }
        // The share shown when none is set is the operation's default, and said to be (docs/07 §7.10).
        let help = match (draft.rate, default) {
            (None, Some(shown)) => trf(
                "{share} is the default: a setting, not a recommendation. The table's other shares are fixed defaults.",
                &[("share", &percent(shown))],
            ),
            _ => tr("A setting you choose, not a recommendation. The table's other shares are fixed defaults.")
                .to_owned(),
        };
        let next = form(ui, SUBSECTION_LEVEL, tr("Settings of the search"), |ui| {
            let mut next = draft;
            let input = NumberInput::new(
                tr("Share of simulated paths the level is to reach"),
                &key,
                draft.rate.or(default),
                Number::Percent,
            )
            .range(Some(LEAST_SHARE), Some(MOST_SHARE))
            .help(&help)
            .required();
            let (committed, id) = number_field_at(ui, buffers, input);
            *share = id;
            if let Some(Some(rate)) = committed {
                next.rate = Some(rate);
            }
            if let Some(scope) = choice(ui, tr("Spending the search scales"), draft.scope, &scope_entries()) {
                next.scope = scope;
            }
            Some(next)
        });
        asked = next.filter(|next: &SearchDraft| *next != draft);
    });
    if let Some(next) = asked {
        intents.push(SpendingIntent::Search(SearchIntent::Edit(next)));
    }
    drawn
}

/// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm searches
/// again, a leave closes the task, asking first when something was typed (docs/ui-style-guide.md §4).
pub(super) fn settle(
    view: &mut SearchView,
    ctx: &Context,
    rtl: bool,
    shell: &ShellModel,
    model: &SpendingModel,
    intents: &mut Vec<SpendingIntent>,
    drawn: Option<FrameDrawn>,
) {
    let Some(frame_drawn) = drawn else { return };
    let Some(task) = model.search_task() else { return };
    // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
    // field in the same pass.
    let edited = intents.iter().rev().find_map(|intent| match intent {
        SpendingIntent::Search(SearchIntent::Edit(draft)) => Some(task.differs(draft)),
        _ => None,
    });
    let typed = edited.unwrap_or_else(|| task.changed());
    // Escape belongs to the warnings panel while it is open.
    let escaped = !shell.panel() && view.frame.escape(ctx, rtl);
    match view.frame.settle(ctx, &frame_drawn, escaped, typed) {
        Some(TaskEnd::Confirm) => intents.push(SpendingIntent::Search(SearchIntent::Confirm)),
        Some(TaskEnd::Leave) => intents.push(SpendingIntent::Search(SearchIntent::Close)),
        // The task has no first question, so nothing asks to switch.
        Some(TaskEnd::Switch | TaskEnd::Stay) | None => {}
    }
}

/// What opening or closing in the pass leaves for the view, given the task open `before` it, by its prefix: an opened
/// task's heading takes the focus and its fields start afresh; a closed one drops what was typed. Whether the task
/// closed, for its tile to take the focus back.
pub(super) fn after(
    view: &mut SearchView,
    model: &SpendingModel,
    buffers: &mut Buffers,
    before: Option<String>,
) -> bool {
    let now = open_prefix(model);
    match (&before, &now) {
        (Some(was), None) => {
            buffers.forget(was);
            true
        }
        (None, Some(now)) => {
            buffers.forget(now);
            view.frame.open();
            false
        }
        _ => false,
    }
}

/// A link asked for another task while this one holds something typed: this one is kept, and its heading takes the
/// focus and is said, as an open task asked for again does (docs/ui-style-guide.md §4).
pub(super) fn kept(view: &mut SearchView) {
    view.frame.open();
}
