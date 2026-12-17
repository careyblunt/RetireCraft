//! The Spending screen's "Change the sustainable spending search" task (docs/ui-style-guide.md §4, docs/07 §7.10,
//! #503): the share of simulated paths the sustainable spending is to reach, and the spending the search scales. Plain
//! Rust: no egui. The view is in [`super::search_task_view`].
//!
//! These are settings of the shell's run, not household data: the confirm hands them to
//! [`ShellModel::set_spending_settings`], which starts the run again, and nothing is saved or journalled. Nothing changes
//! before the confirm. The task still belongs to the household, the plan and the what-if mode it was opened in
//! ([`TaskPlace`]), so it closes as other tasks do when one of them changes; and it closes when the settings it started
//! from are changed elsewhere, as the automation interface can. The settings are ones the user chooses, never
//! recommendations (R17).

use super::spending::SpendingModel;
use super::spending_run::{Scope, Settings};
use super::task::{TaskPlace, TileStatus};
use crate::format::percent;
use crate::i18n::{tr, trf};
use crate::shell::ShellModel;

/// The least share of simulated paths the search takes: 1%.
pub const LEAST_SHARE: f64 = 0.01;
/// The most: every path, 100%.
pub const MOST_SHARE: f64 = 1.0;

/// What the task's fields hold: the run's settings that it changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchDraft {
    /// The share of paths the level is to reach; `None` for the operation's default, until one is typed.
    pub rate: Option<f64>,
    /// The spending the search scales.
    pub scope: Scope,
}

impl SearchDraft {
    /// The draft of `settings`: what the task changes of them. The paths each run draws are not the task's.
    pub fn of(settings: Settings) -> Self {
        SearchDraft { rate: settings.rate, scope: settings.scope }
    }
}

/// Which part of the task a problem is about, so it is said beside it (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchField {
    /// The share of paths.
    Rate,
    /// The task as a whole: the household, the plan or the what-if mode changed, or the settings were changed
    /// elsewhere.
    Whole,
}

/// The "Change the sustainable spending search" task: the settings it started from and what is typed. Nothing reaches
/// the run until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchTask {
    /// What the fields hold.
    pub draft: SearchDraft,
    /// The run's settings as they were when the task opened: what the draft is compared with to know whether anything
    /// was typed, and what the run is to hold still for the task to stay open.
    start: SearchDraft,
    /// Why the last confirm was refused, and the part it is about.
    pub problem: Option<(SearchField, String)>,
    /// Why a request for another task of the screen found this one open with something typed and kept it, said at its
    /// top.
    pub kept: Option<String>,
    /// The household, the plan and the what-if mode it was opened in.
    place: TaskPlace,
    /// Moves on each time the task opens, so its fields start afresh.
    serial: u64,
}

impl SearchTask {
    /// Whether the draft differs from the settings it started from.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the settings the task started from: for a draft edited in the pass that is not yet
    /// the task's.
    pub fn differs(&self, draft: &SearchDraft) -> bool {
        *draft != self.start
    }

    /// Moves on each time the task opens.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Why the last confirm was refused about `field`.
    pub fn problem(&self, field: SearchField) -> Option<&str> {
        self.problem.as_ref().filter(|(f, _)| *f == field).map(|(_, why)| why.as_str())
    }

    /// Why the task must close now that the run asks for `now`: the line to say once the settings it started from were
    /// changed elsewhere, or `None` while they hold.
    fn changed_elsewhere(&self, now: Settings) -> Option<&'static str> {
        if SearchDraft::of(now) == self.start {
            return None;
        }
        Some(if self.changed() {
            tr(
                "The settings of the search were changed elsewhere, so its task was closed, and what was typed was not saved.",
            )
        } else {
            tr("The settings of the search were changed elsewhere, so its task was closed.")
        })
    }
}

/// Something the user asked of the "Change the sustainable spending search" task.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchIntent {
    /// Open the task on the run's settings as they are.
    Open,
    /// What the fields hold changed.
    Edit(SearchDraft),
    /// Search again with the settings typed.
    Confirm,
    /// Close the task, dropping what was typed.
    Close,
}

/// The settings `rate` and `scope` in a few words, such as "80% of paths, all spending". `default` is the share the
/// operation used when none is set, as its last result said: with none set, the words say it is the default
/// (docs/07 §7.10), and name it once a result has.
pub fn search_words(rate: Option<f64>, scope: Scope, default: Option<f64>) -> String {
    match (rate, default, scope) {
        (Some(share), _, Scope::All) => trf("{share} of paths, all spending", &[("share", &percent(share))]),
        (Some(share), _, Scope::DiscretionaryOnly) => {
            trf("{share} of paths, discretionary spending only", &[("share", &percent(share))])
        }
        (None, Some(share), Scope::All) => {
            trf("{share} of paths (the default), all spending", &[("share", &percent(share))])
        }
        (None, Some(share), Scope::DiscretionaryOnly) => {
            trf("{share} of paths (the default), discretionary spending only", &[("share", &percent(share))])
        }
        (None, None, Scope::All) => tr("The default share of paths, all spending").to_owned(),
        (None, None, Scope::DiscretionaryOnly) => {
            tr("The default share of paths, discretionary spending only").to_owned()
        }
    }
}

/// The status of the "Change the sustainable spending search" tile (docs/ui-style-guide.md §3): the run's `settings`
/// in a few words. There are always settings, so it is never "Nothing yet".
pub fn search_tile_status(settings: Settings, default: Option<f64>) -> TileStatus {
    TileStatus::Count(search_words(settings.rate, settings.scope, default))
}

impl SpendingModel {
    /// The "Change the sustainable spending search" task, while it is open.
    pub fn search_task(&self) -> Option<&SearchTask> {
        self.search.as_ref()
    }

    /// Closes the task once the shell is not where it was opened, or its settings were changed elsewhere, and says why.
    /// Read on every refresh, since a change of the settings moves nothing the household's stamp follows.
    pub(super) fn close_search_if_moved(&mut self, shell: &ShellModel) {
        let Some(task) = &self.search else { return };
        let said = task
            .place
            .closes(&TaskPlace::of(shell), task.changed())
            .or_else(|| task.changed_elsewhere(shell.spending_settings()));
        if let Some(said) = said {
            self.said.push(said.to_owned());
            self.search = None;
        }
    }

    /// The expense task is asked for: this task gives way unless something is typed in it, when it is kept, and says
    /// why. Whether the expense task may open.
    pub(super) fn search_gives_way(&mut self) -> bool {
        match &mut self.search {
            Some(task) if task.changed() => {
                let why = tr(
                    "Change the sustainable spending search is still open with what was typed: search again or cancel it, then add the expense.",
                );
                self.said.push(why.to_owned());
                task.kept = Some(why.to_owned());
                false
            }
            _ => {
                self.search = None;
                true
            }
        }
    }

    /// Carries out what was asked of the task.
    pub(super) fn apply_search(&mut self, shell: &mut ShellModel, intent: SearchIntent) {
        match intent {
            SearchIntent::Open => self.open_search_task(shell),
            SearchIntent::Edit(draft) => {
                let Some(task) = self.search.as_mut() else { return };
                // The user is answering, so what was said about the draft before no longer stands.
                if task.draft != draft {
                    task.problem = None;
                }
                task.draft = draft;
            }
            SearchIntent::Confirm => self.confirm_search(shell),
            SearchIntent::Close => {
                self.search = None;
                self.problem = None;
            }
        }
    }

    /// Opens the task on the run's settings as they are. One already open stays as it is. One task is open at a time:
    /// the expense task, open with something typed, is kept and says why; with nothing typed it gives way.
    fn open_search_task(&mut self, shell: &ShellModel) {
        if self.search.is_some() || self.reading.is_none() || self.scenario().is_none() {
            return;
        }
        if let Some(expense) = self.task.as_mut() {
            if expense.changed() {
                let why = tr(
                    "Add or change an expense is still open with what was typed: save it or cancel it, then change the search.",
                );
                self.said.push(why.to_owned());
                expense.kept = Some(why.to_owned());
                return;
            }
            self.task = None;
        }
        self.search_serial += 1;
        let start = SearchDraft::of(shell.spending_settings());
        self.search = Some(SearchTask {
            draft: start,
            start,
            problem: None,
            kept: None,
            place: TaskPlace::of(shell),
            serial: self.search_serial,
        });
        // A problem the hub showed is not the task's.
        self.problem = None;
    }

    /// Refuses the confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_search(&mut self, field: SearchField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.search.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task: hands the settings typed to the shell's run, which runs again at them. The run's settings are
    /// read afresh, and only what the task changes is put on them, so the paths each run draws stay as they are. On a
    /// refusal the task stays open with what was typed, and says why.
    fn confirm_search(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.search.clone() else { return };
        // A second guard: nothing typed in one plan, household or what-if mode is run in another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            return self.refuse_search(SearchField::Whole, why.to_owned());
        }
        let now = shell.spending_settings();
        // A backstop to the task closing when it is read so: settings changed elsewhere are not overwritten.
        if SearchDraft::of(now) != task.start {
            let why = tr(
                "The settings of the search were changed elsewhere since this task was opened, so nothing was changed. Close the task and open it again.",
            );
            return self.refuse_search(SearchField::Whole, why.to_owned());
        }
        if let Some(rate) = task.draft.rate
            && !(LEAST_SHARE..=MOST_SHARE).contains(&rate)
        {
            let why = trf(
                "{share} is outside what the share of paths takes: type a share from 1% to 100%. Nothing was changed.",
                &[("share", &percent(rate))],
            );
            return self.refuse_search(SearchField::Rate, why);
        }
        let next = Settings { rate: task.draft.rate, scope: task.draft.scope, ..now };
        self.search = None;
        self.problem = None;
        if next == now {
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        shell.set_spending_settings(next);
        self.said.push(trf(
            "Changed the settings of the search: {settings}. The search runs again.",
            &[("settings", &search_words(next.rate, next.scope, None))],
        ));
    }
}

/// The confirm's guards, which the task closing on a refresh stands in front of: [`SpendingModel::apply`] reads the
/// shell first, so they are reached here by confirming without that read.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::spending::SpendingIntent;
    use crate::shell::{Intent, Source};
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// A shell over the England sample, kept in a data folder, and a screen's model read over it with the task open and
    /// the spending scaled switched to the discretionary only.
    fn typed_task() -> Got<(tempfile::TempDir, ShellModel, SpendingModel)> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let mut model = SpendingModel::default();
        model.refresh(&shell);
        model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
        let mut draft = model.search_task().map(|t| t.draft).ok_or("the task is open")?;
        draft.scope = Scope::DiscretionaryOnly;
        model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
        Ok((dir, shell, model))
    }

    #[test]
    fn a_confirm_after_what_if_was_switched_unread_is_refused_and_nothing_is_changed() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        let before = shell.spending_settings();
        shell.apply(Intent::SetWhatIf(true));
        model.confirm_search(&mut shell);
        let problem = model.search_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((SearchField::Whole, why)) if why.contains("What-if")),
            "the place guard refuses: {problem:?}"
        );
        assert_eq!(shell.spending_settings(), before, "the run's settings are as they were");
        Ok(())
    }

    #[test]
    fn a_confirm_after_the_settings_changed_unread_is_refused_and_the_change_made_stands() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        // The automation interface, or another screen, changes the share.
        let elsewhere = Settings { rate: Some(0.9), ..shell.spending_settings() };
        shell.set_spending_settings(elsewhere);
        model.confirm_search(&mut shell);
        let problem = model.search_task().and_then(|t| t.problem.clone());
        assert!(
            matches!(&problem, Some((SearchField::Whole, why)) if why.contains("changed elsewhere")),
            "the backstop refuses: {problem:?}"
        );
        assert_eq!(shell.spending_settings(), elsewhere, "and the change made elsewhere stands");
        // Read, the task closes and says so.
        model.refresh(&shell);
        assert!(model.search_task().is_none(), "the task closes once the change is read");
        assert!(model.take_said().iter().any(|s| s.contains("changed elsewhere")), "and says why");
        Ok(())
    }

    #[test]
    fn a_share_outside_what_the_search_takes_is_refused_beside_it_and_what_was_typed_is_kept() -> Got<()> {
        for share in [0.0, 1.5] {
            let (_dir, mut shell, mut model) = typed_task()?;
            let before = shell.spending_settings();
            let mut draft = model.search_task().map(|t| t.draft).ok_or("the task is open")?;
            draft.rate = Some(share);
            model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
            model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Confirm));
            let task = model.search_task().ok_or("the task stays open")?;
            assert!(
                task.problem(SearchField::Rate).is_some(),
                "{share} is refused beside the share: {:?}",
                task.problem
            );
            assert_eq!(task.draft, draft, "with what was typed");
            assert_eq!(shell.spending_settings(), before, "and nothing is changed");
            // Typing again takes the refusal away.
            let mut draft = task.draft;
            draft.rate = Some(0.9);
            model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
            let problem = model.search_task().and_then(|t| t.problem.clone());
            assert!(problem.is_none(), "what was said no longer stands once the user answers: {problem:?}");
        }
        Ok(())
    }

    #[test]
    fn the_confirm_keeps_the_paths_the_run_draws() -> Got<()> {
        let (_dir, mut shell, mut model) = typed_task()?;
        // Set before the task opened, as a script or a test sets them.
        model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Close));
        shell.set_spending_settings(Settings { paths: Some(10), ..Settings::default() });
        model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Open));
        let mut draft = model.search_task().map(|t| t.draft).ok_or("the task is open")?;
        draft.rate = Some(0.9);
        model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Edit(draft)));
        model.apply(&mut shell, SpendingIntent::Search(SearchIntent::Confirm));
        let now = shell.spending_settings();
        assert_eq!(now.rate, Some(0.9), "the share is set");
        assert_eq!(now.paths, Some(10), "and the paths are kept");
        Ok(())
    }
}
