//! The shell's view (docs/07 §11.1, §11.7 C1, C7, C9): the craft-ui `AppShell` with the left rail, the top bar, the
//! content, the warnings panel and the status bar, and the toasts, the dialog, the keyboard and the live regions around
//! them. It reads the [`ShellModel`] and turns what the user does into [`Intent`]s; it changes nothing itself.
//!
//! F6 and Shift+F6 cycle the five regions in the order §11.7 C9 gives: rail, top bar, content, panel, status bar. The
//! craft-ui shell's own pane cycle follows the order its slots claim room in (top, bottom, start, end, body), so the
//! shell unbinds it ([`key_overrides`]) and moves the focus itself, with `focus::request`, to the first control of the
//! next region that has one.

use super::commands::ShellCommand;
use super::create_view::{self, CreateScreen};
use super::manage_view;
use super::model::{Intent, Manage, ManageAnswer, Managing, OpenAnswer, ShellModel, Source, ToastKind};
use super::screens::{Destination, Group, HOUSEHOLDS_ICON, View};
use super::start::{self, NotListed, StartList};
use crate::flat::{self, flat};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::outline;
use crate::panel::Panel;
use crate::screens::accounts_view::AccountsScreen;
use crate::screens::cash_flow_view::CashFlowScreen;
use crate::screens::events_view::EventsScreen;
use crate::screens::figures_view::FiguresScreen;
use crate::screens::home_debts_view::HomeDebtsScreen;
use crate::screens::household_view::HouseholdScreen;
use crate::screens::income_view::IncomeScreen;
use crate::screens::needs;
use crate::screens::net_worth_view::{NetWorthGo, NetWorthScreen};
use crate::screens::scenarios_view::ScenariosScreen;
use crate::screens::settings::{Preferences, RunChoices};
use crate::screens::settings_view::SettingsScreen;
use crate::screens::spending_view::SpendingScreen;
use crate::screens::timeline_view::TimelineScreen;
use crate::screens::withdrawals_view::WithdrawalsScreen;
use crate::sentences::{self, Said};
use craft::behavior::{ColumnWidth, DisplayOrder, IconId, ItemSource, SelectionChange};
use craft::egui::text::{LayoutJob, TextWrapping};
use craft::egui::{
    Color32, ColorImage, Context, FontId, Galley, Id, Key, Modifiers, Rect, Shape, TextFormat, Ui, Vec2, pos2, vec2,
};
use craft::keymap::Overrides;
use craft::quit::{CloseAnswer, CloseScope};
use craft::theme::Variant;
use craft::theme::variant::Tone;
use craft::theme::{Mode, Ramp, RampKind, Rgba, TypeRole};
use craft::ui::bars::StatusProgress;
use craft::ui::buttons::{Button, ButtonOutput, ToggleButton};
use craft::ui::contract::{
    ActivateOn, Bind, CollectionEvent, Entry, Gap, LeastWidth, MemoKey, MemoProps, Pad, PadEdges, Props as _, RowAlign,
    Scroll, Show as _, ShowCollection as _, ShowContainer as _, Sizing,
};
use craft::ui::dialog::{PromptChoice, StandardPrompt, UnsavedChangesDialog};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::fonts::FontRef;
use craft::ui::form::Field;
use craft::ui::layout::CellAlign;
use craft::ui::layout::measure_slot;
use craft::ui::layout_components::{Grid, Row, Stack};
use craft::ui::list::{List, ListRow, RowEvent, RowInk, ThumbSize, TrailingFace, TrailingPart};
use craft::ui::notices::{Notice, NoticeAction};
use craft::ui::pickers::Select;
use craft::ui::primitives::textures::Revision;
use craft::ui::primitives::{DocRun, IconSpec, paint_icon};
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::runtime::commands::{self, CommandSet as _, FireSource, Fired, NavCommand};
use craft::ui::runtime::env::{Env, EnvValue, Label, WindowKey};
use craft::ui::runtime::focus::{self, FocusRequest, FocusTarget};
use craft::ui::runtime::keys::{Intent as KeyIntent, with_window_intents};
use craft::ui::runtime::toast::{self, Toast, ToastAction, ToastEnd, ToastId};
use craft::ui::shell::slots::STATUS;
use craft::ui::shell::{AppShell, Slot, SlotSize};
use craft::ui::style::{DataColor, Ink, StyleCx, SurfaceKind};
use craft::ui::tabs::{Tab, TabKind, TabStrip};
use retirecraft_ops::sample;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The key of the rail's slot.
const RAIL: &str = "rail";
/// The key of the top bar's slot.
const TOP: &str = "top";
/// The key of the warnings panel's slot.
const PANEL: &str = "warnings";

/// Start's actions on a household's row, in the order the keyboard walks them, each with its trailing part and its icon
/// (#390). craft-ui draws trailing parts from the end edge, so the screen shows them reversed (CL-26).
const MANAGE: [(Manage, TrailingPart, IconId); 3] = [
    (Manage::Rename, TrailingPart::new(1), flat::RENAME),
    (Manage::Duplicate, TrailingPart::new(2), flat::COPY),
    (Manage::Delete, TrailingPart::new(3), flat::REMOVE),
];

/// The open household's row action that opens the "Change the household" task (#457): first in the keyboard's walk,
/// so drawn last from the end edge (CL-26), with its icon.
const CHANGE: (TrailingPart, IconId) = (TrailingPart::new(4), IconId::new("adjustments"));

/// The name of the open household's "Change the household" row action, with the household: "Change Smith household"
/// (rule 21).
pub fn change_label(household: &str) -> String {
    trf("Change {household}", &[("household", household)])
}

/// The name of an action on a household's row, with the household it acts on: "Delete Smith household" (rule 21).
pub fn manage_label(what: Manage, household: &str) -> String {
    let name = [("household", household)];
    match what {
        Manage::Rename => trf("Rename {household}", &name),
        Manage::Duplicate => trf("Duplicate {household}", &name),
        Manage::Delete => trf("Delete {household}", &name),
    }
}

/// A region of the window, in the order F6 visits them (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Region {
    /// The left rail.
    Rail,
    /// The top bar.
    TopBar,
    /// The content.
    Content,
    /// The warnings panel.
    Panel,
    /// The status bar.
    StatusBar,
}

impl Region {
    /// Every region, in F6 order.
    pub const ALL: [Region; 5] = [Region::Rail, Region::TopBar, Region::Content, Region::Panel, Region::StatusBar];

    /// The region's name, which F6 announces and the pane carries.
    pub fn title(self) -> &'static str {
        match self {
            Region::Rail => tr("Screens"),
            Region::TopBar => tr("Top bar"),
            Region::Content => tr("Content"),
            Region::Panel => tr("Warnings"),
            Region::StatusBar => tr("Status bar"),
        }
    }
}

/// The key overrides the window runs under: the craft-ui pane moves unbound, so F6 reaches the shell, which cycles the
/// regions in the order C9 gives.
pub fn key_overrides() -> Arc<Overrides> {
    let mut overrides = Overrides::new();
    overrides.insert(NavCommand::NextPane.id(), Vec::new());
    overrides.insert(NavCommand::PreviousPane.id(), Vec::new());
    Arc::new(overrides)
}

/// What one region drew in its real run: what the user asked, and the controls the keyboard moves to.
#[derive(Default)]
struct Drawn {
    intents: Vec<Intent>,
    /// The region's first control: where F6 puts the focus.
    first: Option<Id>,
    /// The warnings button, which Escape on the panel returns the focus to.
    warnings: Option<Id>,
    /// The What-if switch, which the focus goes back to when the banner's action ends the mode.
    what_if: Option<Id>,
    /// The open household's "Change the household" action was pressed on Start (#457).
    change: bool,
}

/// What the view keeps between passes: where each region is, and the controls the keyboard moves to.
#[derive(Default)]
struct Keep {
    rects: BTreeMap<Region, Rect>,
    first: BTreeMap<Region, Id>,
    warnings_button: Option<Id>,
    /// The "N new warnings" toasts posted and not yet ended.
    warning_toasts: Vec<ToastId>,
    /// The panel was opened and its first control is to take the focus.
    focus_panel: bool,
    /// The focus is to go back to the warnings button.
    focus_opener: bool,
    /// The What-if switch.
    what_if_button: Option<Id>,
    /// The focus is to go to the What-if switch: the banner it was in has gone.
    focus_what_if: bool,
    /// Whether the window lays out right to left, as the shell's body last found it.
    rtl: bool,
    /// Preferences was asked for away from its row, by its chord or another way to run its command: the view it opens
    /// is to be said.
    say_preferences: bool,
    /// The view changed away from the focus: its title is to be said.
    say_view: bool,
    /// Start's list is to take the focus: the row whose action had it was deleted.
    focus_list: bool,
    /// The screen's heading is to take the focus: a household was created and opened on it (#391).
    focus_screen: bool,
    /// The name typed in Start's rename or duplicate question, and the question it is for.
    typed: Option<(u64, String)>,
    /// The sample chosen in Start's sample choice: its place in the choice, the first by default.
    sample_choice: usize,
}

/// The window's shell: the view model and what the view keeps.
pub struct Shell {
    /// The view model.
    pub model: ShellModel,
    keep: Keep,
    intents: Vec<Intent>,
    /// What the window says above Start's content: the settings' problems, from the app.
    notes: Vec<String>,
    /// The Accounts screen.
    accounts: AccountsScreen,
    /// The Home and debts screen.
    home_debts: HomeDebtsScreen,
    /// The Income screen.
    income: IncomeScreen,
    /// The Spending screen.
    spending: SpendingScreen,
    /// The Cash flow screen and the Tax year inspector.
    cash_flow: CashFlowScreen,
    /// The Timeline.
    timeline: TimelineScreen,
    /// Net worth (#537).
    net_worth: NetWorthScreen,
    /// The Events hub, whose tasks the Timeline's events open.
    events: EventsScreen,
    /// The Scenarios screen.
    scenarios: ScenariosScreen,
    /// The Withdrawals screen.
    withdrawals: WithdrawalsScreen,
    /// The Figures screen.
    figures: FiguresScreen,
    /// The Settings screen.
    settings: SettingsScreen,
    /// Start's Create form (§11.8).
    pub create: CreateScreen,
    /// Start's "Change the household" task (#457).
    household: HouseholdScreen,
    /// The samples Start's sample choice offers, each with where it opens from and its name, read once: the built-in
    /// sample first, then each sample of the registry of a pack the window offers (#164).
    samples: Vec<(Source, String)>,
}

impl Shell {
    /// The shell over `model`.
    pub fn new(model: ShellModel) -> Self {
        let builtin = sample::household().ok().map(|household| (Source::Sample, household.name));
        let registry = sample::SAMPLES
            .iter()
            .filter(|s| s.id != sample::ID && crate::packs::offered(s.pack))
            .filter_map(|s| s.household().ok().map(|household| (Source::Registry(s.id.to_owned()), household.name)));
        let samples = builtin.into_iter().chain(registry).collect();
        Shell {
            model,
            keep: Keep::default(),
            intents: Vec::new(),
            notes: Vec::new(),
            accounts: AccountsScreen::default(),
            home_debts: HomeDebtsScreen::default(),
            income: IncomeScreen::default(),
            spending: SpendingScreen::default(),
            cash_flow: CashFlowScreen::default(),
            timeline: TimelineScreen::default(),
            net_worth: NetWorthScreen::default(),
            events: EventsScreen::default(),
            scenarios: ScenariosScreen::default(),
            withdrawals: WithdrawalsScreen::default(),
            figures: FiguresScreen::default(),
            settings: SettingsScreen::default(),
            create: CreateScreen::default(),
            household: HouseholdScreen::default(),
            samples,
        }
    }

    /// Sets what Start says above its content: problems the app met that the user is to know about (rule 15).
    pub fn set_notes(&mut self, notes: Vec<String>) {
        self.notes = notes;
    }

    /// Puts the app's settings as they are saved, and what this run uses in their place, for the Settings screen to show.
    /// A change the app has not taken yet is kept.
    pub fn set_preferences(&mut self, prefs: Preferences, run: RunChoices) {
        self.settings.model.set(prefs, run);
    }

    /// Asks for `intent` as a control of the window would: it is carried out in the next pass, after what was drawn,
    /// with what it means for the focus. Screenshot mode turns what-if on and opens the warnings panel this way (§11.6).
    pub fn request(&mut self, intent: Intent) {
        self.intents.push(intent);
    }

    /// Whether a task or form open on any screen holds something typed that is not confirmed, and still belongs to
    /// the household and mode shown now.
    fn typed(&self) -> bool {
        let model = &self.model;
        self.accounts.model.typed_at(model)
            || self.home_debts.model.typed_at(model)
            || self.income.model.typed_at(model)
            || self.spending.model.typed_at(model)
            || self.events.model.typed_at(model)
            || self.household.model.typed_at(model)
            || self.scenarios.model.typed_at(model)
            || self.withdrawals.model.typed_at(model)
    }

    /// The app's settings as the user changed them on the Settings screen, once: the app saves and applies them.
    pub fn take_preferences(&mut self) -> Option<Preferences> {
        self.settings.model.take_change()
    }

    /// Shows the window's shell and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // F6 is read before anything is drawn, so no control sees it.
        let step = take_f6(&ctx);
        let title = self.model.view().heading();
        let panel = self.model.panel();
        let output = AppShell::new(WindowKey::main())
            .window_title(tr("RetireCraft"))
            .body_label(title)
            .top(
                Slot::new(TOP).size(SlotSize::Content).label(Region::TopBar.title()),
                |_| None,
                |ui, _, s: &mut Shell| {
                    s.top_bar(ui);
                },
            )
            .bottom(
                Slot::new(STATUS).size(SlotSize::Content).label(Region::StatusBar.title()),
                |_| None,
                |ui, _, s: &mut Shell| s.status_bar(ui),
            )
            .start(
                Slot::new(RAIL).size(SlotSize::Content).label(Region::Rail.title()),
                |_| None,
                |ui, _, s: &mut Shell| {
                    s.rail(ui);
                },
            )
            .end(
                Slot::new(PANEL).size(SlotSize::Content).visible(panel).label(Region::Panel.title()),
                |_| None,
                |ui, _, s: &mut Shell| s.panel(ui),
            )
            .body(|ui, cx, s: &mut Shell| {
                s.keep.rtl = cx.env.direction().is_rtl();
                one_surface(ui, |ui| s.content(ui));
            })
            .show(ui, self);
        let mut rects = BTreeMap::new();
        rects.insert(Region::Content, output.regions.body);
        for (key, rect) in &output.regions.slots {
            let region = match *key {
                RAIL => Region::Rail,
                TOP => Region::TopBar,
                PANEL => Region::Panel,
                STATUS => Region::StatusBar,
                _ => continue,
            };
            rects.insert(region, *rect);
        }
        self.keep.rects = rects;
        if !panel {
            self.keep.first.remove(&Region::Panel);
        }
        self.escape(&ctx);
        // The unsaved-changes question holds the focus until it is answered: F6 does not take it out of the dialog.
        if let Some(forward) = step
            && self.model.pending().is_none()
            && self.model.closing().is_none()
            && self.model.managing().is_none()
        {
            self.cycle(&ctx, forward);
        }
        for intent in std::mem::take(&mut self.intents) {
            self.apply(intent);
        }
        self.model.poll();
        self.effects(&ctx);
        // After the screens are drawn and what they asked for is done, so a task confirmed or closed in this frame
        // is not counted when the window is closed in the next (#417).
        self.model.set_typed(self.typed());
        self.model.set_creating(self.create.typed());
    }

    /// Carries out an intent, with what it means for the focus.
    fn apply(&mut self, intent: Intent) {
        let banner = matches!(intent, Intent::KeepWhatIf | Intent::DiscardWhatIf);
        // A household deleted takes its row, and the action that had the focus, away: the list takes it.
        let deleted = matches!(intent, Intent::AnswerManage(ManageAnswer::Delete { .. }));
        let say = matches!(intent, Intent::OpenPreferences) && std::mem::take(&mut self.keep.say_preferences);
        let before = self.model.view();
        match intent {
            Intent::SetPanel(true) if !self.model.panel() => self.keep.focus_panel = true,
            Intent::SetPanel(false) if self.model.panel() => self.keep.focus_opener = true,
            _ => {}
        }
        self.model.apply(intent);
        if deleted && self.model.managing().is_none() {
            self.keep.focus_list = true;
        }
        // Keep or Discard took the banner, and its focused action, away: the focus goes to the switch, not nowhere.
        if banner && !self.model.what_if() {
            self.keep.focus_what_if = true;
        }
        // Preferences opened by its chord changed the view away from the focus, which stays where it was: the new view
        // is said, as F6 says the region it moves to (rule 21).
        if say && self.model.view() != before {
            self.keep.say_view = true;
        }
    }

    /// Escape that no control took closes the warnings panel and returns the focus to the button that opened it (C9).
    /// A dialog takes its own Escape before this reads it.
    fn escape(&mut self, ctx: &Context) {
        if !self.model.panel() {
            return;
        }
        let closed = with_window_intents(ctx, self.keep.rtl, |intents| intents.take(KeyIntent::Cancel));
        if closed {
            self.intents.push(Intent::SetPanel(false));
        }
    }

    /// Moves the focus to the first control of the next region that has one, forward or back, and says its name.
    fn cycle(&mut self, ctx: &Context, forward: bool) {
        let focused = ctx.memory(|memory| memory.focused()).and_then(|id| ctx.read_response(id)).map(|r| r.rect);
        let here = focused.and_then(|rect| {
            Region::ALL
                .into_iter()
                .find(|region| self.keep.rects.get(region).is_some_and(|r| r.contains(rect.center())))
        });
        let order: Vec<Region> =
            Region::ALL.into_iter().filter(|region| self.keep.first.contains_key(region)).collect();
        let Some(next) = next_region(&order, here, forward) else { return };
        if let Some(id) = self.keep.first.get(&next) {
            focus::request(ctx, FocusTarget::Id(*id));
            announce(ctx, next.title(), Politeness::Polite);
        }
    }

    /// Posts the toasts and makes the announcements the model asks for, and moves the focus where an intent left it.
    fn effects(&mut self, ctx: &Context) {
        let window = WindowKey::main();
        for message in self.model.take_toasts() {
            let toast = Toast::new(message.text);
            let toast = match message.kind {
                ToastKind::Done => toast,
                // An error stays until it is dismissed (§11.1).
                ToastKind::Error => toast.tone(Tone::Bad).timeout(None),
                ToastKind::Warnings => toast.tone(Tone::Warn).action(ToastAction::new(tr("Show warnings"))),
            };
            let id = toast::post(ctx, &window, toast);
            if message.kind == ToastKind::Warnings {
                self.keep.warning_toasts.push(id);
            }
        }
        // A "N new warnings" toast whose action was taken opens the panel.
        let mut open_panel = false;
        self.keep.warning_toasts.retain(|id| match toast::end(ctx, *id) {
            Some(ToastEnd::Action(_)) => {
                open_panel = true;
                false
            }
            Some(_) => false,
            None => true,
        });
        if open_panel {
            self.apply(Intent::SetPanel(true));
        }
        // A screen's link changed the view: the new screen's heading takes the focus, and its title is said (rule 21).
        if self.model.take_arrival() {
            self.keep.focus_screen = true;
            self.keep.say_view = true;
            ctx.request_repaint();
        }
        if std::mem::take(&mut self.keep.say_view) {
            announce(ctx, self.model.view().title(), Politeness::Polite);
        }
        for text in self.model.take_announcements() {
            announce(ctx, &text, Politeness::Polite);
        }
        if std::mem::take(&mut self.keep.focus_opener)
            && let Some(id) = self.keep.warnings_button
        {
            focus::request(ctx, FocusTarget::Id(id));
        }
        if std::mem::take(&mut self.keep.focus_what_if)
            && let Some(id) = self.keep.what_if_button
        {
            focus::request(ctx, FocusTarget::Id(id));
        }
    }

    /// Records what a region drew.
    fn drawn(&mut self, region: Region, drawn: Drawn) {
        match drawn.first {
            Some(id) => {
                self.keep.first.insert(region, id);
            }
            None => {
                self.keep.first.remove(&region);
            }
        }
        if drawn.warnings.is_some() {
            self.keep.warnings_button = drawn.warnings;
        }
        if drawn.what_if.is_some() {
            self.keep.what_if_button = drawn.what_if;
        }
        self.intents.extend(drawn.intents);
    }

    /// The left rail (§11.1): the brand banner, then Households and the destinations under their group headings, which
    /// scroll when the window is short, and Preferences at the foot. The rows are painted by the app on craft-ui buttons
    /// (craft-libs CL-24): flat, each with its icon, the open one on a band. Without a household open only Households works, and the rest say so by
    /// being disabled.
    fn rail(&mut self, ui: &mut Ui) {
        let model = &self.model;
        let (view, open) = (model.view(), model.household().is_some());
        // The slot grows as wide as its content and offers its whole height without giving it, so the rail is shown in
        // a rect of its own, as craft-ui's pages place their side menus: as wide as its rows take, at least the side
        // menu's width, and the slot's height, which it fills, so its footer stands at the foot.
        let room = ui.available_rect_before_wrap();
        let rows = measure_slot(ui, room.width(), |ui| {
            Stack::new().pad(Pad::Control).show(ui, |ui, _| {
                banner(ui);
                rail_rows(ui, view, open);
                preferences_row(ui, view, open);
            });
        });
        // The rows' buttons paint no name, so they measure no wider than the side menu's least width: the rail is also
        // made as wide as its widest row's icon, name and chord, inside the rail's own padding (`Pad::Control`).
        let tokens = Env::of(ui).tokens.clone();
        let inset = tokens.space.pad.control * 2.0;
        let width = rows.x.max(rail_widest(ui) + inset).max(LeastWidth::SideMenu.points(&tokens)).min(room.width());
        let rect = Rect::from_min_size(room.min, vec2(width, room.height()));
        let mut shown = Stack::new()
            .fill()
            .pad(Pad::Control)
            .gap(Gap::Tight)
            .scroll(Scroll::vertical())
            .header(|ui, _| banner(ui))
            .footer(|ui, _| preferences_row(ui, view, open))
            .show_at_taking_room(ui, rect, |ui, _| rail_rows(ui, view, open));
        if let Some(drawn) = shown.settle(|_, drawn| std::mem::take(drawn)) {
            self.drawn(Region::Rail, drawn);
        }
    }

    /// Carries out the shell's commands that fired since the last frame, by their chord, their control or the automation
    /// interface: the window hands them over from the frame's output.
    pub fn run(&mut self, fired: &[Fired]) {
        for fired in fired {
            match ShellCommand::from_ref(&fired.command) {
                Some(ShellCommand::Preferences) => {
                    self.intents.push(Intent::OpenPreferences);
                    // From its own row the focus is on the row, which says it is selected; from anywhere else the view
                    // it opens is said.
                    if !matches!(fired.source, FireSource::Pointer | FireSource::Access) {
                        self.keep.say_preferences = true;
                    }
                }
                None => {}
            }
        }
    }

    /// The top bar: the scenario selector, what-if, Save, Undo, Redo and the warnings button, at the end edge; the what-if
    /// banner under them while the mode is on, with Keep and Discard (C4). It shows no title: the content's heading
    /// names the screen (#388).
    fn top_bar(&mut self, ui: &mut Ui) {
        let model = &self.model;
        let open = model.household().is_some();
        let unsaved = model.unsaved();
        let sample = model.is_sample();
        let (can_undo, can_redo) = model.can_undo_redo();
        let entries: Vec<Entry<String>> =
            model.scenarios().iter().map(|s| Entry::new(s.id.clone(), s.name.clone())).collect();
        let mut scenario = model.scenario().unwrap_or_default().to_owned();
        let (what_if, panel) = (model.what_if(), model.panel());
        let held = model.what_if_edits().len();
        // In the what-if mode the count is the what-if run's, and says so.
        let count_of = |count: Option<&str>, what_if: bool| match (count, what_if) {
            (Some(n), false) => trf("Warnings: {n}", &[("n", n)]),
            (Some(n), true) => trf("What-if warnings: {n}", &[("n", n)]),
            // Before the scenario has run, nothing is known about its warnings: "0" would claim there are none.
            (None, false) => tr("Warnings: not run yet").to_owned(),
            (None, true) => tr("What-if warnings: not run yet").to_owned(),
        };
        let known = model.warning_count().map(|n| n.to_string());
        let count = count_of(known.as_deref(), what_if);
        // Every state the count can be in, in the language in use: the button keeps the widest one's room, so the
        // controls before it stay still when a run lands or the mode changes (#301). A count keeps the room of four
        // digits whatever it is, so a count that grows up to 9999 does not move them either; only a longer one widens it.
        let more = "9".repeat(known.as_ref().map_or(0, String::len).max(4));
        let counts =
            [count_of(Some(&more), false), count_of(Some(&more), true), count_of(None, false), count_of(None, true)];
        // Save's words change with an edit, and back with the what-if mode, so it keeps the room of the wider too.
        let saves = [tr("Save").to_owned(), tr("Save changes").to_owned()];
        let mut shown = Stack::new().pad(Pad::Control).gap(Gap::Tight).fill_width().show(ui, |ui, _| {
            let mut drawn = Drawn::default();
            // The controls stay at the end edge, where they were beside the title, and the warnings button stays next to
            // the panel it opens.
            Row::new().align(RowAlign::End).fill_width().gap(Gap::Tight).show(ui, |ui, _| {
                if open {
                    // The what-if mode works on one scenario, so the selector waits until it ends, and says why.
                    let mut select = Select::new(tr("Plan"), Bind::bound(&mut scenario), &entries);
                    if what_if {
                        select = select
                            .enabled(false)
                            .description(tr("Finish or discard the what-if edits to choose another plan."));
                    }
                    let picked = select.show(ui);
                    // F6 lands on a control it can focus: the What-if switch while the selector is disabled.
                    if !what_if {
                        drawn.first = Some(picked.response.id);
                    }
                    if let Some(id) = picked.events.committed() {
                        drawn.intents.push(Intent::SelectScenario(id.clone()));
                    }
                    // A flat toggle with words and an icon: on, the switch in the icon turns over and the toggle
                    // stands on the accent's plate, so the state shows in shape as well as colour (rule 21). The
                    // toggle measures with its on icon, so turning it over moves nothing.
                    let mode = flat(ui, |ui| {
                        ToggleButton::new(tr("What-if"), Bind::given(what_if))
                            .icon(flat::WHAT_IF_OFF)
                            .on_icon(flat::WHAT_IF_ON)
                            .description(if what_if {
                                tr("Turning what-if mode off discards the edits it holds.")
                            } else {
                                tr("Holds edits on a copy of the household, without saving them, and shows what they would do.")
                            })
                            .show(ui)
                    });
                    drawn.what_if = Some(mode.edit.response.id);
                    drawn.first = drawn.first.or(Some(mode.edit.response.id));
                    if mode.clicks > 0 {
                        drawn.intents.push(Intent::SetWhatIf(!what_if));
                    }
                }
                // With no household open, a household renamed on Start can still be saved, and its rename undone (#390).
                if open || unsaved || can_undo || can_redo {
                    // The unsaved state shows in the button's words, not in a colour alone (C9).
                    let (label, why) = if what_if {
                        (tr("Save"), tr("Nothing is saved in what-if mode."))
                    } else if sample {
                        (tr("Save"), tr("A sample household is never saved."))
                    } else if unsaved {
                        (tr("Save changes"), tr("There are unsaved changes to the household or its figures."))
                    } else {
                        (tr("Save"), tr("Everything is saved."))
                    };
                    let save = Button::new(label)
                        .icon(flat::SAVE)
                        .room_for(widest(ui, &saves).to_owned())
                        .description(why)
                        .enabled(unsaved && !what_if);
                    if flat(ui, |ui| save.show(ui)).clicks > 0 {
                        drawn.intents.push(Intent::Save);
                    }
                    // In the what-if mode Undo and Redo take back and make again the held edits.
                    let (undo, redo) = if what_if {
                        (tr("Undoes the latest what-if edit."), tr("Makes the what-if edit last undone again."))
                    } else {
                        (tr("Undoes the latest change."), tr("Makes the change last undone again."))
                    };
                    let undo = Button::new(tr("Undo")).icon(flat::UNDO).description(undo).enabled(can_undo);
                    if flat(ui, |ui| undo.show(ui)).clicks > 0 {
                        drawn.intents.push(Intent::Undo);
                    }
                    let redo = Button::new(tr("Redo")).icon(flat::REDO).description(redo).enabled(can_redo);
                    if flat(ui, |ui| redo.show(ui)).clicks > 0 {
                        drawn.intents.push(Intent::Redo);
                    }
                }
                let warnings = Button::new(count.clone())
                    .icon(flat::WARNINGS)
                    .room_for(widest(ui, &counts).to_owned())
                    .description(tr("Shows or hides the warnings panel."))
                    .selected(panel);
                let warnings = flat(ui, |ui| warnings.show(ui));
                drawn.first = drawn.first.or(Some(warnings.response.id));
                drawn.warnings = Some(warnings.response.id);
                if warnings.clicks > 0 {
                    drawn.intents.push(Intent::SetPanel(!panel));
                }
            });
            if what_if {
                // The banner says the mode in words, so it is not colour alone (C4). Each action is its own Tab stop.
                let message = trn(
                    u64::try_from(held).unwrap_or(u64::MAX),
                    "{n} edit is held on a copy of the household.",
                    "{n} edits are held on a copy of the household.",
                );
                let banner = Notice::new(Tone::Info, message)
                    .title(tr("What-if: not saved"))
                    .lines([tr(
                        "\"Keep as new plan\" copies this plan with the edits, and also makes any other plan the edits create. Edits to the household itself, such as its people and accounts, then apply to every plan.",
                    )])
                    .action(NoticeAction::new(tr("Keep as new plan")).enabled(held > 0))
                    .action(NoticeAction::new(tr("Discard")))
                    .footer_actions()
                    .show(ui);
                match banner.action {
                    Some(0) => drawn.intents.push(Intent::KeepWhatIf),
                    Some(1) => drawn.intents.push(Intent::DiscardWhatIf),
                    _ => {}
                }
            }
            drawn
        });
        if let Some(drawn) = shown.settle(|_, drawn| std::mem::take(drawn)) {
            self.drawn(Region::TopBar, drawn);
        }
    }

    /// The content: the screen's name as its heading, which is not drawn, the view's tabs, where its destination has
    /// more than one view, then the view itself, and the unsaved-changes question while it waits.
    fn content(&mut self, ui: &mut Ui) {
        let view = self.model.view();
        let mut drawn = Drawn::default();
        let pending = self.model.pending().map(|p| p.name.clone());
        let closing = self.model.closing().map(str::to_owned);
        let leaving = self.model.leaving_asked();
        let dropped_on_open = self.model.dropped();
        let dropped_on_close = self.model.dropped_on_close();
        let saves = self.model.unsaved();
        // The screen's name heads the content for a screen reader; the top bar no longer shows it (#388).
        outline::screen_heading(ui, view.heading(), &mut self.keep.focus_screen);
        let mut shown = Stack::new().show(ui, |ui, _| {
            let mut drawn = Drawn::default();
            // A destination of one view has no strip of one tab, which would repeat the rail's entry (rule 21).
            if let Some(destination) = view.destination().filter(|d| d.tabbed()) {
                Stack::new().pad(Pad::Control).pad_edges(PadEdges::Inline).show(ui, |ui, _| {
                    let picked = view_tabs(ui, destination, view);
                    drawn.first = Some(picked.id);
                    drawn.intents.extend(picked.view.map(Intent::Show));
                });
            }
            drawn
        });
        if let Some(header) = shown.settle(|_, drawn| std::mem::take(drawn)) {
            drawn = header;
        }
        // What the plan still needs (#392, rule 15): in place of a result of zeros, or above a real one.
        let needs = if matches!(view, View::Overview | View::Uncertainty) { self.model.needs() } else { Vec::new() };
        let mut asked = None;
        match view {
            View::Overview | View::Uncertainty if needs::blocks(&needs) => asked = needs::page(ui, &needs, view),
            View::Start => {
                let start = self.start(ui);
                drawn.first = drawn.first.or(start.first);
                drawn.intents.extend(start.intents);
                // The task opens in Start's place, in the next pass (docs/ui-style-guide.md §4).
                if start.change {
                    let Shell { model, household, .. } = self;
                    household.open(model);
                    ui.ctx().request_repaint();
                }
            }
            View::Overview => {
                let mut to_net_worth = false;
                // "Show all warnings (n)" says the panel's count, which takes in the Uncertainty run too.
                let count = self.model.warning_count();
                if let Some(screen) = self.model.projection() {
                    screen.set_panel_count(count);
                    screen.set_needs(needs.clone());
                    Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| screen.show(ui));
                    asked = screen.take_form_request();
                    // "Show all warnings" on the Overview opens the panel.
                    if screen.take_panel_request() {
                        drawn.intents.push(Intent::SetPanel(true));
                    }
                    // Its link to what net worth is made of opens Net worth, whose heading takes the focus (#537).
                    if screen.take_net_worth_request() {
                        to_net_worth = true;
                    }
                }
                if to_net_worth {
                    self.model.go_to(View::NetWorth);
                }
            }
            View::Uncertainty => {
                let mut to_overview = false;
                if let Some(screen) = self.model.uncertainty() {
                    screen.set_needs(needs.clone());
                    Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| screen.show(ui));
                    asked = screen.take_form_request();
                    // Its link to the Overview, where the share of paths that last is said once, opens it.
                    to_overview = screen.take_overview_request();
                }
                if to_overview {
                    self.model.go_to(View::Overview);
                }
            }
            View::Accounts => {
                let Shell { model, accounts, .. } = self;
                accounts.show(ui, model);
            }
            View::HomeAndDebts => {
                let Shell { model, home_debts, .. } = self;
                home_debts.show(ui, model);
            }
            View::Timeline => {
                let Shell { model, timeline, events, .. } = self;
                // An event opened from the timeline opens its task on Events, with it chosen (#510).
                if let Some(id) = timeline.show(ui, model)
                    && events.model.open(model, &id)
                {
                    drawn.intents.push(Intent::Show(View::Events));
                }
                // With no tab above it, F6 puts the focus on the screen's own first control.
                drawn.first = drawn.first.or(timeline.first_control());
            }
            View::NetWorth => {
                let Shell { model, net_worth, events, .. } = self;
                match net_worth.show(ui, model) {
                    // Its links go where each part is changed; the heading there takes the focus.
                    Some(NetWorthGo::View(view)) => model.go_to(view),
                    // An event marked on its chart opens its task on Events, with it chosen, as the Timeline's Open
                    // does (#541). An event the plan no longer has opens nothing, and Net worth stays.
                    Some(NetWorthGo::Event(id)) if events.model.open(model, &id) => {
                        drawn.intents.push(Intent::Show(View::Events));
                    }
                    Some(NetWorthGo::Event(_)) | None => {}
                }
                // With no tab above it, F6 puts the focus on the screen's own first control.
                drawn.first = drawn.first.or(net_worth.first_control());
            }
            View::Events => {
                let Shell { model, events, .. } = self;
                events.show(ui, model);
                drawn.first = drawn.first.or(events.first_control());
            }
            View::Income => {
                let Shell { model, income, .. } = self;
                income.show(ui, model);
                // With no tab above it, F6 puts the focus on the screen's own first control.
                drawn.first = drawn.first.or(income.first_control());
            }
            View::Expenses | View::SpendingRule => {
                let Shell { model, spending, .. } = self;
                spending.show(ui, model, view);
            }
            View::CashFlow | View::TaxYear => {
                let Shell { model, cash_flow, .. } = self;
                // Picking a year on Cash flow opens the inspector on it; "Run again" runs both again.
                if let Some(intent) = cash_flow.show(ui, model, view) {
                    drawn.intents.push(intent);
                }
            }
            View::Scenarios => {
                let Shell { model, scenarios, .. } = self;
                scenarios.show(ui, model);
                drawn.first = drawn.first.or(scenarios.first_control());
            }
            View::Withdrawals => {
                let Shell { model, withdrawals, .. } = self;
                // "Run again" runs the Cash flow run again, which the screen reads.
                if let Some(intent) = withdrawals.show(ui, model) {
                    drawn.intents.push(intent);
                }
                drawn.first = drawn.first.or(withdrawals.first_control());
            }
            View::Figures => {
                let Shell { model, figures, .. } = self;
                figures.show(ui, model);
            }
            View::Settings => {
                let Shell { model, settings, .. } = self;
                settings.show(ui, model);
            }
        }
        if let Some(form) = asked {
            self.model.ask_form(form);
        }
        if let Some(name) = pending {
            let words = Words {
                scope: CloseScope::Close,
                unsaved: trf(
                    "{household} has unsaved changes. Save them before another household is opened?",
                    &[("household", &name)],
                ),
                title: tr("Open another household").to_owned(),
                dropping: tr("Opening another household drops work that is not saved:").to_owned(),
                proceed: tr("Open").to_owned(),
            };
            if let Some(answer) = ask_leaving(ui, leaving, &name, &words, &dropped_on_open, saves) {
                drawn.intents.push(Intent::AnswerOpen(answer));
            }
        }
        if let Some(name) = closing {
            let words = Words {
                scope: CloseScope::Quit,
                unsaved: trf(
                    "{household} has unsaved changes. Save them before the window closes?",
                    &[("household", &name)],
                ),
                title: tr("Close the window").to_owned(),
                dropping: tr("Closing the window drops work that is not saved:").to_owned(),
                proceed: tr("Close").to_owned(),
            };
            if let Some(answer) = ask_leaving(ui, leaving, &name, &words, &dropped_on_close, saves) {
                drawn.intents.push(Intent::AnswerClose(answer));
            }
        }
        if let Some(managing) = self.model.managing().cloned()
            && let Some(answer) = self.manage_question(ui, &managing)
        {
            drawn.intents.push(Intent::AnswerManage(answer));
        }
        self.drawn(Region::Content, drawn);
    }

    /// Start's question about renaming, duplicating or deleting a household, with the name typed so far kept across
    /// passes for it alone.
    fn manage_question(&mut self, ui: &mut Ui, managing: &Managing) -> Option<ManageAnswer> {
        if self.keep.typed.as_ref().map(|(serial, _)| *serial) != Some(managing.serial) {
            self.keep.typed = Some((managing.serial, manage_view::first_name(managing)));
        }
        let (_, typed) = self.keep.typed.as_mut()?;
        manage_view::question(ui, managing, typed)
    }

    /// Start: three panels (§11.2, #424), each with its icon, title and description. The households of the data folder
    /// in the Open panel, full width ([`households`]); under it Create and the samples side by side ([`samples_body`]).
    /// Each says plainly what is not built yet. Tab and reading order go Open, Create, Sample.
    fn start(&mut self, ui: &mut Ui) -> Drawn {
        // The Create form, while it is open, takes Start's place (§11.8).
        if self.create.is_open() {
            let Shell { model, create, keep, .. } = self;
            let first = create.show(ui, model);
            // Created and opened: the focus goes to the heading of the screen it landed on.
            if !create.is_open() && model.view() != View::Start {
                keep.focus_screen = true;
            }
            return Drawn { first, ..Drawn::default() };
        }
        // The "Change the household" task, while it is open, takes Start's place too; once it closes, the list takes the
        // focus back, on the open household's row (docs/ui-style-guide.md §4).
        if self.household.is_open() {
            let Shell { model, household, .. } = self;
            let first = household.show(ui, model);
            return Drawn { first, ..Drawn::default() };
        }
        let focus_create = self.create.take_focus_opener(ui);
        let what_if = self.model.what_if();
        let mut open_create = false;
        let notes = self.notes.clone();
        let samples = self.samples.clone();
        let listed = self.model.start_rows();
        let open = self.model.household().map(str::to_owned);
        // The open household with no row of its own, such as a sample, which is held in memory and never saved: its
        // task's button sits under the list instead (#457).
        let listed_open = listed.as_ref().is_ok_and(|rows| rows.iter().any(|r| r.open));
        let unlisted = self.model.household_name().filter(|_| !listed_open).map(str::to_owned);
        // The task closed: the focus goes back to what opened it, the open household's row or the button. A row's
        // trailing part can't be given the focus (CL-32), so it goes to the row the Change part is on.
        let closed = self.household.take_closed();
        let focus_change = closed && unlisted.is_some();
        self.keep.focus_list |= closed && unlisted.is_none();
        // In the what-if mode Start offers no Rename, Duplicate or Delete, and says why (§11.8, C4).
        let refusal = self.model.manage_refusal();
        let focus_list = std::mem::take(&mut self.keep.focus_list);
        let mut chosen = self.keep.sample_choice;
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            for note in &notes {
                Notice::new(Tone::Warn, note.clone()).show(ui);
            }
            // The households, full width; under them Create and the samples side by side, one under the other in a
            // window too narrow for both (#424). Each panel's body gives back what it drew in its last run.
            let (mut drawn, listed_rows) = Panel::new(tr("Open a household"))
                .icon(HOUSEHOLDS_ICON)
                .description(tr("Opens a household saved in the data folder."))
                .show(ui, |ui| {
                    let unlisted = unlisted.as_deref().map(|name| (name, focus_change));
                    households(ui, &listed, Open { id: open.as_deref(), unlisted }, refusal, focus_list)
                })
                .unwrap_or_default();
            // The two short panels, each at least `least` high where they sit side by side: the height of the taller
            // the last pass found, so their edges line up whatever the width and the size of the text (#424).
            // The list had the focus and has no row left.
            let left_empty = focus_list && !listed_rows;
            let mut short_panels = |ui: &mut Ui, least: Option<f32>| {
                let mut create = Panel::new(tr("Create a new household")).icon(flat::ADD).description(tr(
                    "A household of your own, with its people and a first plan, saved in the data folder.",
                ));
                let mut sample = Panel::new(tr("Open a sample household"))
                    .icon(SAMPLE_ICON)
                    .description(tr("Opens a household built into the app, to see how a plan looks."));
                if let Some(least) = least {
                    create = create.least_height(least);
                    sample = sample.least_height(least);
                }
                let (create, create_height) = create.show_measured(ui, |ui| {
                    Text::new(tr("Accounts, income and spending are added after.")).shade(Shade::Muted).show(ui);
                    // Not in what-if mode, which writes nothing (§11.8, C4): the reason is said.
                    if what_if {
                        Text::new(tr(
                            "A household can't be created in what-if mode. Keep or discard the what-if edits first.",
                        ))
                        .shade(Shade::Muted)
                        .show(ui);
                    }
                    // The last household was deleted, and its action with it: the next stop in Tab order takes the
                    // focus (rule 21), this button, or the sample choice while what-if mode disables it.
                    create_view::opener(ui, focus_create || (left_empty && !what_if), !what_if)
                });
                let (sample, sample_height) =
                    sample.show_measured(ui, |ui| samples_body(ui, &samples, &mut chosen, left_empty && what_if));
                (create, sample, create_height.max(sample_height))
            };
            // craft-libs CL-29: a grid's fill columns stack only when their cells' least widths don't fit, and a panel
            // that fills its column has none of its own, so the panels would narrow to a word rather than stack. Side
            // by side while each can be a dialog's least content wide (`size.dialog.least`), stacked otherwise.
            let least = LeastWidth::Dialog.points(&Env::of(ui).tokens);
            let gap = Env::of(ui).tokens.space.gap.section;
            let tallest = ui.scope_id().with(std::any::TypeId::of::<Panel>());
            let (create, sample) = if ui.available_width() >= 2.0 * least + gap {
                let shared = ui.ctx().data(|d| d.get_temp::<f32>(tallest));
                let shown = Grid::new(SHORT_PANELS)
                    .cells(CellAlign::Top)
                    .gap(Gap::Section)
                    .show(ui, |ui, _| short_panels(ui, shared))
                    .inner;
                let (create, sample, height) = shown.unwrap_or_default();
                // A height that changed is the panels' next pass's: the window draws again to give it them.
                if crate::pass::real(ui.ctx()) && shared.is_none_or(|shared| (shared - height).abs() > 0.5) {
                    ui.ctx().data_mut(|d| d.insert_temp(tallest, height));
                    ui.ctx().request_repaint();
                }
                (create, sample)
            } else {
                // Stacked, each keeps its own height.
                ui.ctx().data_mut(|d| d.remove::<f32>(tallest));
                let (create, sample, _) = short_panels(ui, None);
                (create, sample)
            };
            if let Some((clicked, id)) = create {
                open_create |= clicked;
                drawn.first = drawn.first.or(Some(id));
            }
            if let Some(sample) = sample {
                drawn.first = drawn.first.or(sample.first);
                drawn.intents.extend(sample.intents);
            }
            drawn
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        self.keep.sample_choice = chosen;
        if open_create {
            // The plan starts by default in the month of the window's today, the day its calendars open on (#470).
            self.create.open(self.model.session(), Env::of(ui).today());
        }
        drawn
    }

    /// The warnings panel: Issues first, then by tax year, person and account (§11.1, C8), each warning as its sentence
    /// with what it concerns in a details line under it ([`sentences::said`]).
    fn panel(&mut self, ui: &mut Ui) {
        let context = self.model.warning_context();
        let groups: Option<Vec<(String, Vec<Said>)>> = self.model.current_warnings().map(|groups| {
            groups
                .into_iter()
                .map(|(title, warnings)| (title, warnings.iter().map(|w| w.said(context)).collect()))
                .collect()
        });
        // Kept until the panel's real run has drawn: a slot sized by its content is measured first.
        let take_focus = self.keep.focus_panel;
        let what_if = self.model.what_if();
        let mut shown = Stack::new()
            .pad(Pad::Control)
            .gap(Gap::Tight)
            .wrap_width(craft::ui::contract::WrapWidth::Column)
            .scroll(Scroll::vertical())
            .show(ui, |ui, _| {
                let mut drawn = Drawn::default();
                let heading = if what_if { tr("What-if warnings") } else { tr("Warnings") };
                outline::heading(ui, heading);
                let mut close = flat::icon_button(tr("Close warnings"), flat::CLOSE).variant(flat::GHOST);
                if take_focus {
                    close = close.request_focus(focus::FocusRequest::Take);
                }
                let close = close.show(ui);
                drawn.first = Some(close.response.id);
                if close.clicks > 0 {
                    drawn.intents.push(Intent::SetPanel(false));
                }
                let groups = match &groups {
                    None => {
                        Text::new(tr("This plan has not run yet, so its warnings are not known."))
                            .shade(Shade::Muted)
                            .show(ui);
                        return drawn;
                    }
                    Some(groups) => groups,
                };
                if groups.is_empty() {
                    Text::new(tr("No warnings.")).shade(Shade::Muted).show(ui);
                }
                for (title, warnings) in groups {
                    outline::subheading(ui, title.clone());
                    for warning in warnings {
                        sentences::show(ui, warning);
                    }
                }
                drawn
            });
        if let Some(drawn) = shown.settle(|_, drawn| std::mem::take(drawn)) {
            self.keep.focus_panel = false;
            self.drawn(Region::Panel, drawn);
        }
    }

    /// The status bar, in §11.1's three groups in order: the household, the balances and the figures; the run's mode
    /// and progress; the hint. The groups wrap whole onto new lines in a narrow window, and never interleave.
    fn status_bar(&mut self, ui: &mut Ui) {
        let status = self.model.status();
        let mut shown = Row::new().wrap(true).pad(Pad::Control).gap(Gap::Section).show(ui, |ui, _| {
            let mut drawn = Drawn::default();
            Row::new().gap(Gap::Section).show(ui, |ui, _| {
                if let Some(household) = &status.household {
                    Text::new(household.clone()).show(ui);
                }
                if let Some(balances) = &status.balances {
                    Text::new(balances.clone()).show(ui);
                }
                if let Some(figures) = &status.figures {
                    let link = flat::button(figures.clone())
                        .variant(flat::GHOST)
                        .description(tr("Opens the Figures screen."))
                        .show(ui);
                    drawn.first = Some(link.response.id);
                    if link.clicks > 0 {
                        drawn.intents.push(Intent::Show(View::Figures));
                    }
                }
            });
            if status.run_mode.is_some() || status.progress.is_some() {
                Row::new().gap(Gap::Section).show(ui, |ui, _| {
                    if let Some(mode) = &status.run_mode {
                        Text::new(mode.clone()).show(ui);
                    }
                    if let Some((done, paths)) = status.progress {
                        // A run that does not know how much it has to do yet reports nothing, rather than none done.
                        let fraction = (paths > 0).then(|| done as f32 / paths as f32);
                        let out = StatusProgress::new(tr("Projection"), fraction).cancel(tr("Cancel")).show(ui);
                        if out.cancelled {
                            drawn.intents.push(Intent::CancelRun);
                        }
                    }
                });
            }
            Text::new(status.hint.clone()).shade(Shade::Muted).show(ui);
            drawn
        });
        if let Some(drawn) = shown.settle(|_, drawn| std::mem::take(drawn)) {
            self.drawn(Region::StatusBar, drawn);
        }
    }
}

/// The columns Start's two short panels share: an equal share of the width each (#424).
const SHORT_PANELS: &[ColumnWidth] = &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)];

/// The icon of Start's sample panel: a household to try, as a play mark.
const SAMPLE_ICON: IconId = IconId::new("play");

/// The household open now, as Start's Open panel shows it: its id, and, when it has no row in the list, its name and
/// whether the button that opens its task takes the focus.
struct Open<'a> {
    id: Option<&'a str>,
    unlisted: Option<(&'a str, bool)>,
}

/// The body of Start's Open panel: the households of the data folder as a list, one Tab stop whose arrows move along
/// the rows, with the row actions while `refusal` is `None` and the reason they are not offered when it is not; then
/// the line about what comes later. A click or Enter opens a row, through the same path as any open, so unsaved changes
/// are asked about first (#389). `open` is the household open now; with `focus_list` the list takes the focus a delete
/// left. Gives back what it drew, and whether it drew any row.
fn households(
    ui: &mut Ui,
    listed: &Result<Vec<start::StartRow>, NotListed>,
    open: Open<'_>,
    refusal: Option<&'static str>,
    focus_list: bool,
) -> (Drawn, bool) {
    let Open { id: open, unlisted } = open;
    let mut drawn = Drawn::default();
    let mut listed_rows = false;
    match listed {
        // No data folder on purpose: said plainly.
        Err(NotListed::Unread(line)) => {
            Text::new(line.clone()).shade(Shade::Muted).show(ui);
        }
        // The list could not be read: why, in words (rule 15).
        Err(NotListed::Failed(error)) => {
            Notice::new(Tone::Warn, error.clone()).show(ui);
        }
        Ok(rows) if rows.is_empty() => {
            Text::new(start::empty_line()).show(ui);
        }
        Ok(rows) => {
            let list = List::<String>::new(tr("Your households"))
                .activate(ActivateOn::Click)
                .current(open.map(str::to_owned))
                .sizing(Sizing::FillWidth)
                .natural_height(true)
                .show_items(ui, &StartList(rows), &mut |key, _| {
                    let Some(row) = rows.iter().find(|row| row.id == *key) else { return ListRow::spacer() };
                    let (icon, tone, ink) = if row.opens() {
                        (HOUSEHOLDS_ICON, Tone::Neutral, RowInk::Normal)
                    } else {
                        (flat::WARNINGS, Tone::Warn, RowInk::Muted)
                    };
                    let mut line = ListRow::new(row.name.clone())
                        .detail(row.details.clone())
                        .icon(IconSpec::svg(icon))
                        .tone(tone)
                        .ink(ink);
                    if let Some(reason) = &row.reason {
                        line = line.lines(reason.clone()).line_limit(4);
                    }
                    // Each action is a stop of its own, reached from the row by the arrow that goes forward, and named
                    // with the household it acts on (rule 21).
                    // The open household's people are changed in its task, also in what-if mode, where the edit is
                    // held on the copy as any other is (#457).
                    if row.open && row.opens() {
                        let (part, face) = CHANGE;
                        line =
                            line.trailing_part(part, TrailingFace::Icon(IconSpec::svg(face)), change_label(&row.name));
                    }
                    if refusal.is_none() {
                        for (what, part, face) in MANAGE {
                            let offered = if what == Manage::Delete { row.deletes() } else { row.renames() };
                            if offered {
                                let name = manage_label(what, &row.name);
                                line = line.trailing_part(part, TrailingFace::Icon(IconSpec::svg(face)), name);
                            }
                        }
                    }
                    line
                });
            drawn.first = Some(list.response.id);
            listed_rows = true;
            if focus_list {
                focus::request(ui.ctx(), FocusTarget::Id(list.response.id));
            }
            for event in list.events {
                match event {
                    CollectionEvent::Activate(id) => {
                        // The open household is already open: choosing it goes to it.
                        let intent = if open == Some(id.as_str()) {
                            Intent::Show(View::Overview)
                        } else {
                            Intent::Open(Source::Stored(id))
                        };
                        drawn.intents.push(intent);
                    }
                    CollectionEvent::Item(id, RowEvent::Trailing { part, .. }) if part == CHANGE.0 => {
                        drawn.change |= rows.iter().any(|row| row.id == id && row.open);
                    }
                    CollectionEvent::Item(id, RowEvent::Trailing { part, .. }) => {
                        if let Some((what, _, _)) = MANAGE.into_iter().find(|(_, p, _)| *p == part) {
                            drawn.intents.push(Intent::Manage(what, id));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    // The open household with no row here: its "Change the household" task opens from a button of its own (#457).
    if let Some((name, focus)) = unlisted {
        Text::new(trf(
            "{household} is open. It is not saved in the data folder, so it has no row in the list.",
            &[("household", name)],
        ))
        .shade(Shade::Muted)
        .show(ui);
        let mut button = flat::icon_button(change_label(name), CHANGE.1)
            .description(tr("Changes the people of the household: their names, dates of birth and facts."));
        if focus {
            button = button.request_focus(FocusRequest::Take);
        }
        let out = button.show(ui);
        drawn.first = drawn.first.or(Some(out.response.id));
        drawn.change |= out.clicks > 0;
    }
    // In the what-if mode Start offers no Rename, Duplicate or Delete, and says why (§11.8, C4).
    if let Some(refusal) = refusal {
        Text::new(refusal).shade(Shade::Muted).show(ui);
    }
    Text::new(tr(
        "Restoring an earlier saved copy of a household, and other ways of organizing households, come in a later release.",
    ))
    .shade(Shade::Muted)
    .show(ui);
    (drawn, listed_rows)
}

/// The body of Start's sample panel: the line that a sample is invented and never saved, then a choice of `samples`
/// by their names and, beside it where the panel has the room, Go, which opens the one chosen (#424). `chosen` is the
/// choice's place in `samples`, the first by default. With `take_focus` the choice takes the focus. Gives back what it
/// drew, the choice its first control.
fn samples_body(ui: &mut Ui, samples: &[(Source, String)], chosen: &mut usize, take_focus: bool) -> Drawn {
    let mut drawn = Drawn::default();
    Text::new(tr("The sample is invented, and labelled as a sample wherever it is shown. It is never saved."))
        .shade(Shade::Muted)
        .show(ui);
    // A sample's name is its household's, through the catalogue as any text the app shows.
    let entries: Vec<Entry<usize>> =
        samples.iter().enumerate().map(|(i, (_, name))| Entry::new(i, tr_text(name))).collect();
    if *chosen >= samples.len() {
        *chosen = 0;
    }
    // The field takes its content's width, not the row's, so Go sits beside it; they wrap only where both don't fit.
    Row::new().wrap(true).gap(Gap::Tight).show(ui, |ui, _| {
        // The choice's label is shown beside it, so its name starts with what is seen.
        let label = tr("Sample");
        let choice = Field::new(label)
            .sizing(Sizing::Content)
            .show(ui, |ui, _| Select::new(label, Bind::bound(&mut *chosen), &entries).show(ui));
        if let Some(choice) = choice.inner {
            drawn.first = Some(choice.response.id);
            if take_focus {
                focus::request(ui.ctx(), FocusTarget::Id(choice.response.id));
            }
        }
        let go = flat::icon_button(tr("Go"), flat::OPEN_HOUSEHOLD).description(tr("Opens the sample chosen.")).show(ui);
        drawn.first = drawn.first.or(Some(go.response.id));
        // Once, from the real run: the row's measuring run draws Go too.
        if go.clicks > 0
            && crate::pass::real(ui.ctx())
            && let Some((source, _)) = samples.get(*chosen)
        {
            drawn.intents.push(Intent::Open(source.clone()));
        }
    });
    drawn
}

/// The rail's rows above its foot: Households, then each group's heading and destinations (§11.1). `view` is the view
/// shown; without a household `open`, only Households is enabled.
fn rail_rows(ui: &mut Ui, view: View, open: bool) -> Drawn {
    let mut drawn = Drawn::default();
    let start = view == View::Start;
    let mut households = RailRow::new(tr("Households"), HOUSEHOLDS_ICON, start, true);
    households.description = Some(tr("Opens Start, where a household is opened or a sample tried.").to_owned());
    if let Some(households) = show_rail_row(ui, &households) {
        drawn.first = Some(households.response.id);
        if households.clicks > 0 {
            drawn.intents.push(Intent::Show(View::Start));
        }
    }
    for group in Group::ALL {
        // Set in by the padding a side-menu row puts before its icon, `space.pad.roomy`: a heading lines up with
        // the rows' icons, not with their names.
        Stack::new().pad(Pad::Roomy).pad_edges(PadEdges::Inline).show(ui, |ui, _| {
            outline::group_heading(ui, group.title());
        });
        for destination in group.destinations().iter().copied() {
            let on = view.destination() == Some(destination);
            let row = show_rail_row(ui, &RailRow::new(destination.title(), destination.icon(), on, open));
            if row.is_some_and(|row| row.clicks > 0) {
                drawn.intents.push(Intent::Show(destination.first()));
            }
        }
    }
    drawn
}

/// The rail's foot: Preferences, a command, so its chord, this row and automation run the same thing (rule 14). The
/// row shows the chord; its activation reaches the shell through [`Shell::run`].
fn preferences_row(ui: &mut Ui, view: View, open: bool) {
    let on = view.destination() == Some(Destination::Preferences);
    let mut row = RailRow::new(Destination::Preferences.title(), Destination::Preferences.icon(), on, open);
    row.command = Some(ShellCommand::Preferences);
    row.chord = preferences_chord(ui);
    show_rail_row(ui, &row);
}

/// The chord Preferences' row shows: its command's, in the scope's notation.
fn preferences_chord(ui: &Ui) -> Option<String> {
    commands::resolve(ui.ctx(), ShellCommand::Preferences).chord_text.as_deref().map(str::to_owned)
}

/// The width of the rail's widest row face: Households, each destination, and Preferences with its chord.
fn rail_widest(ui: &Ui) -> f32 {
    let chord = preferences_chord(ui);
    let destinations =
        Group::ALL.iter().flat_map(|group| group.destinations().iter().map(|destination| destination.title()));
    std::iter::once(rail_face_width(ui, tr("Households"), None))
        .chain(destinations.map(|title| rail_face_width(ui, title, None)))
        .chain(std::iter::once(rail_face_width(ui, Destination::Preferences.title(), chord.as_deref())))
        .fold(0.0, f32::max)
}

/// The rail's brand banner: the app icon and the name, "Retire" in ink and "Craft" in the accent. The name is set in
/// the heading's type, a step larger than the rows' names under it, and the icon is a medium thumbnail high
/// (`size.thumb.md`). It is decoration and the app's name, so it is one label, "RetireCraft", and no tab stop.
fn banner(ui: &mut Ui) {
    let env = Env::of(ui);
    let face = env.tokens.typography.heading;
    Row::new().gap(Gap::Tight).pad(Pad::Control).show(ui, |ui, _| {
        // The icon is decoration: the name beside it says what it shows. Its image is made at the pixels it is shown
        // at, so the display draws it one texel to a pixel; a change of scale or size set makes it again, at the new
        // size, under the same key.
        let pixels = icon_pixels(env.tokens.size.thumb.md, ui.ctx().pixels_per_point());
        let image = move || app_icon(pixels);
        Picture::new(Label::Empty, ICON_KEY, &image)
            .extent(PictureSize::Thumb(ThumbSize::Medium))
            .revision(Revision::new(u64::from(pixels)))
            .show(ui);
        let style = StyleCx::of_env(ui.ctx(), &env);
        let tokens = &env.tokens;
        let run = |text: &str, colour| {
            DocRun::new(text.to_owned(), FontRef::proportional(), face.size, DataColor::new(style.color(colour).egui()))
                .bold()
        };
        // The name is a name, not a translation; the catalogue may still write it another way, which then shows whole
        // in ink.
        let name = tr("RetireCraft");
        let spans = match name.split_once("Craft") {
            Some((retire, "")) => vec![run(retire, tokens.color.text.normal), run("Craft", tokens.color.accent.text)],
            _ => vec![run(name, tokens.color.text.normal)],
        };
        Text::spans(&spans).show(ui);
    });
}

/// The key the app icon's texture is stored under.
const ICON_KEY: u64 = 0x5245_5449_5245;

/// The pixels on a side of an icon `side` points high at `pixels_per_point`: at least one.
fn icon_pixels(side: f32, pixels_per_point: f32) -> u32 {
    let pixels = (side * pixels_per_point).round();
    if pixels.is_finite() && pixels >= 1.0 { pixels as u32 } else { 1 }
}

/// The app icon `pixels` on a side, as the banner shows it: its texture is kept under [`ICON_KEY`], at the revision of
/// its side, so it is made again only when that changes.
fn app_icon(pixels: u32) -> ColorImage {
    match retirecraft_icon::render(pixels) {
        Ok(image) => {
            let side = [image.width() as usize, image.height() as usize];
            ColorImage::from_rgba_unmultiplied(side, image.as_raw())
        }
        // The artwork is built in; should it not decode, the banner shows the name alone.
        Err(_) => ColorImage::default(),
    }
}

/// The surface the content shares with the rail and the bars (#387): the chrome, which craft-ui paints under every
/// slot, so the window reads as one surface with the slots' rules between its regions.
pub const CONTENT_SURFACE: SurfaceKind = SurfaceKind::Chrome;

/// Shows `body`, the content, in a container of [`CONTENT_SURFACE`] that fills the body, as craft-ui's own chrome panes
/// are: the container paints the surface and gives it to everything inside, so the scroll fades, list rows and other
/// parts that read the surface under them take the chrome, not the window's background.
///
/// craft-libs CL-21: the shell's body pane takes no surface the app can set (a slot's is always the chrome), so the
/// window's `surface.background` showed under the content. Undo: set the body's surface through craft-ui and show
/// `body` directly.
fn one_surface(ui: &mut Ui, mut body: impl FnMut(&mut Ui)) {
    Stack::new().surface(CONTENT_SURFACE).sizing(Sizing::Fill).show(ui, |ui, _| body(ui));
}

/// The accent seed the window's theme derives its accent from (`RootEnv::accent`), set beside it at the root: the rail
/// takes its selected row's tone from the same ramp (craft-libs CL-16). `None`, where nothing sets it, leaves the rail
/// craft-ui's own selected row.
// craft-libs CL-19: craft-ui keeps the root's accent seed private, so the app gives it again as this value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccentSeed(pub Option<Rgba>);

impl EnvValue for AccentSeed {
    fn root() -> Self {
        AccentSeed(None)
    }
}

impl MemoProps for AccentSeed {
    fn key(&self, key: &mut MemoKey) {
        let [r, g, b, a] = self.0.map_or([0; 4], |seed| seed.0);
        key.write(&[u8::from(self.0.is_some()), r, g, b, a]);
    }
}

/// The step of craft-theme's ramp of the accent seed (`Ramp::from_seed`, chromatic; 1 is the lightest in light mode and
/// the darkest in dark) that the selected rail row is toned with, in light mode. craft-ui lays its grey band over it.
const RAIL_TONE_LIGHT: usize = 5;
/// The same in dark mode.
const RAIL_TONE_DARK: usize = 3;

/// The light tone of the accent the selected rail row stands on in `mode` (#375): a step of craft-theme's own ramp of
/// `seed`, so it follows the seed and the theme's ramp rather than a colour picked here.
pub fn rail_tone(seed: Rgba, mode: Mode) -> Rgba {
    let step = match mode {
        Mode::Light => RAIL_TONE_LIGHT,
        Mode::Dark => RAIL_TONE_DARK,
    };
    Ramp::from_seed(seed, mode, RampKind::Chromatic).step(step)
}

/// A row of the rail: a destination's name and icon, `selected` while its screen is open and `enabled` as given. The
/// row is a craft-ui button that the app paints the face of (craft-libs CL-24).
struct RailRow {
    /// The name, shown and given to the button as its accessible name.
    label: String,
    icon: IconId,
    selected: bool,
    enabled: bool,
    /// The accessible description.
    description: Option<String>,
    /// The command the row runs, whose chord it shows after its name.
    command: Option<ShellCommand>,
    chord: Option<String>,
}

impl RailRow {
    fn new(label: &str, icon: IconId, selected: bool, enabled: bool) -> Self {
        RailRow { label: label.to_owned(), icon, selected, enabled, description: None, command: None, chord: None }
    }

    /// The row's button: full width and as high as its line, its name for screen readers, its state and its command,
    /// with nothing painted on it but its focus ring. [`show_rail_row`] paints the rest.
    fn button(&self) -> Button<'static> {
        let mut button = Button::new(self.label.clone())
            .painted(Label::Empty)
            .variant(RAIL_ROW)
            .sizing(Sizing::Fill)
            .least_width(LeastWidth::SideMenu)
            .selected(self.selected)
            .enabled(self.enabled);
        if let Some(description) = &self.description {
            button = button.description(description.clone());
        }
        if let Some(command) = self.command {
            button = button.command(command);
        }
        button
    }
}

/// A rail row's band under the pointer: the rail's ink at about a tenth, as craft-ui's side-menu row has it.
const RAIL_HOVER_ALPHA: u8 = 26;
/// The band of the open row and of a press: the ink at about a sixth.
const RAIL_SHOWN_ALPHA: u8 = 46;
/// A disabled row's name and icon: the ink at a little under half.
const RAIL_DISABLED_ALPHA: u8 = 110;

/// Shows a rail row: a line `size.bar.tab_large` high, filled by the row's button, with its face painted over it. `None`
/// where the row did not show in this pass.
///
/// craft-libs CL-24: craft-ui's side-menu row sets its name in the large body role (`TypeRole::BodyLarge`, 15 pt in the
/// compact size set) and pads it `space.pad.segment` above and below, so it stands 40 px high, and neither can be set.
/// The rail's rows are 13 pt in about 32 px, as FigCraft has them (#397): the name in `typography.title`'s size at
/// regular weight, the row `size.bar.tab_large` high. So the button is a plain one with no label or icon painted, and
/// this paints the side-menu row's face on it as craft-ui does: the icon (`size.icon.lg`) at `space.pad.roomy` from the
/// reading start, the name a section gap after it, the chord after the name, in the rail's ink, dimmed while disabled;
/// the band under the pointer, of a press and of the open row; and, craft-libs CL-16, the light tone of the accent
/// under the open row's band. The button keeps the row's role, name, description, state, focus ring, activation and
/// command. Undo: show the button with its icon in `ControlPlace::SideMenu` again once the side-menu row takes its type
/// role and height from the app, and delete [`RailRow`]'s painting, [`rail_widest`] and [`rail_face_width`] with the
/// rail-width term and the tooltip that use them, the three alpha constants and the fill of
/// [`rail_row_look`].
// The tone assumes standard contrast: gate it on the contrast if a high-contrast setting is ever wired (CL-16).
fn show_rail_row(ui: &mut Ui, row: &RailRow) -> Option<ButtonOutput> {
    // A bar's large tab is the theme's 32 px control height (38 px comfortable), the height of FigCraft's rows; the
    // rail and list row tokens are 30 px or less.
    let height = Env::of(ui).tokens.size.bar.tab_large;
    // A name cut to fit the row shows whole in the button's tooltip, as craft-ui's own cut labels do. The row takes the
    // width its parent offers, so that is the room it has.
    let cut = rail_face_width(ui, &row.label, None) > ui.available_width();
    let mut shown = None;
    Row::new().fill_width().least_height(height).show(ui, |ui, _| {
        // A place in the paint order before the row's own shapes, filled once the row's rect is known.
        let behind = ui.painter().add(Shape::Noop);
        let mut button = row.button();
        if cut {
            button = button.tooltip(row.label.clone());
        }
        let out = button.show(ui);
        paint_rail_row(ui, row, &out, behind);
        shown = Some(out);
    });
    shown
}

/// Paints `row`'s face on its button `out`: its plates in the slot `behind`, before the button's shapes, and its icon,
/// name and chord over it.
fn paint_rail_row(ui: &Ui, row: &RailRow, out: &ButtonOutput, behind: craft::egui::layers::ShapeIdx) {
    let env = Env::of(ui);
    let tokens = &env.tokens;
    let style = StyleCx::of_env(ui.ctx(), &env).with_variant(RAIL_ROW);
    let rect = out.response.rect;
    // The ink of the surface the rail stands on, as craft-ui's side menu takes it.
    let ink = match style.surface_ink {
        Ink::OnDark => tokens.color.text.on_strong,
        Ink::Accent => tokens.color.accent.text,
        _ => tokens.color.text.normal,
    };
    // The row's corners, as its focus ring takes them from its variant.
    let radius = style.variant_look().radius;
    let mut plates = Vec::new();
    if row.selected
        && let AccentSeed(Some(seed)) = env.get::<AccentSeed>()
    {
        plates.push(Shape::rect_filled(rect, radius, style.color(rail_tone(seed, env.view().mode())).egui()));
    }
    let band = if row.selected || (row.enabled && out.held) {
        Some(RAIL_SHOWN_ALPHA)
    } else if row.enabled && out.response.hovered() {
        Some(RAIL_HOVER_ALPHA)
    } else {
        None
    };
    if let Some(alpha) = band {
        plates.push(Shape::rect_filled(rect, radius, style.color(ink.with_alpha(alpha)).egui()));
    }
    ui.painter().set(behind, Shape::Vec(plates));

    let text = style.color(if row.enabled { ink } else { ink.with_alpha(RAIL_DISABLED_ALPHA) });
    let direction = env.view().direction();
    let rtl = direction.is_rtl();
    // A span `width` wide that starts `from` the row's reading start, the row's height high.
    let span = |from: f32, width: f32| {
        let left = if rtl { rect.max.x - from - width } else { rect.min.x + from };
        Rect::from_min_max(pos2(left, rect.min.y), pos2(left + width, rect.max.y))
    };
    let (pad, side) = (tokens.space.pad.roomy, tokens.size.icon.lg);
    let gap = rail_gap(ui);
    let icon = span(pad, side);
    paint_icon(
        ui.painter(),
        tokens,
        direction,
        Rect::from_center_size(icon.center(), Vec2::splat(side)),
        &IconSpec::from(row.icon.clone()).color(text),
    );
    let start = pad + side + gap;
    let room = (rect.width() - start - pad).max(0.0);
    let name = |width| rail_name(ui, &row.label, text.egui(), width);
    // The chord goes after the whole name where both fit, and is dropped before the name is cut.
    let muted = style.variant_look().muted.off;
    let muted = if row.enabled { muted.rest } else { muted.disabled };
    let chord = row.chord.as_deref().map(|chord| rail_chord(ui, chord, muted.egui()));
    let whole = name(f32::INFINITY);
    let (label, chord) = match chord {
        Some(chord) if whole.size().x + gap + chord.size().x <= room => (whole, Some(chord)),
        _ if whole.size().x <= room => (whole, None),
        _ => (name(room), None),
    };
    let middle = rect.center().y;
    let slot = span(start, label.size().x);
    let chord_from = start + label.size().x + gap;
    ui.painter().galley(pos2(slot.min.x, middle - label.size().y / 2.0), label, text.egui());
    if let Some(chord) = chord {
        let slot = span(chord_from, chord.size().x);
        ui.painter().galley(pos2(slot.min.x, middle - chord.size().y / 2.0), chord, muted.egui());
    }
}

/// The gap between a rail row's icon and its name, and between its name and its chord: a section gap, or the control's
/// own where that is larger, as craft-ui's side menu sets it.
fn rail_gap(ui: &Ui) -> f32 {
    let env = Env::of(ui);
    let gap = StyleCx::of_env(ui.ctx(), &env).control().gap;
    env.tokens.space.gap.section.max(gap)
}

/// `words` laid out on one line in the regular face at `size`, in `colour`, cut with an ellipsis to `width`.
fn rail_line(ui: &Ui, words: &str, size: f32, colour: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(words.to_owned(), TextFormat::simple(FontId::proportional(size), colour));
    job.wrap = TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

/// A rail row's name, at the title's size in the regular face (craft-libs CL-24).
fn rail_name(ui: &Ui, name: &str, colour: Color32, width: f32) -> Arc<Galley> {
    rail_line(ui, name, Env::of(ui).tokens.typography.title.size, colour, width)
}

/// A rail row's chord, at the caption's size.
fn rail_chord(ui: &Ui, chord: &str, colour: Color32) -> Arc<Galley> {
    rail_line(ui, chord, Env::of(ui).tokens.typography.caption.size, colour, f32::INFINITY)
}

/// The width of a rail row's face showing `name` whole, and `chord` after it: the icon and the name, and the chord,
/// with their gaps, inside the row's padding at each side. A row narrower than this cuts its name, or drops its chord.
fn rail_face_width(ui: &Ui, name: &str, chord: Option<&str>) -> f32 {
    let env = Env::of(ui);
    let tokens = &env.tokens;
    let gap = rail_gap(ui);
    // The colour doesn't change the width; the rail's ink is as good as any.
    let ink = StyleCx::of_env(ui.ctx(), &env).color(tokens.color.text.normal).egui();
    let name = rail_name(ui, name, ink, f32::INFINITY).size().x;
    let chord = chord.map_or(0.0, |chord| gap + rail_chord(ui, chord, ink).size().x);
    tokens.space.pad.roomy * 2.0 + tokens.size.icon.lg + gap + name + chord
}

/// The variant of a rail row: a ghost with the control's small corners (`radius.control`), so the focus ring is a
/// rounded rectangle, not a pill (#386), and with no fill or edge in any state, as [`show_rail_row`] paints the row's
/// plates.
// craft-libs CL-16: the ghost's corners are the button's, a pill in the suite's size sets. craft-libs CL-24: the row's
// plates are painted by the app. Undo: show the rows as `Variant::GHOST` once craft-ui's side-menu look has small
// corners and its row takes the app's type role and height.
const RAIL_ROW: Variant =
    Variant::Custom(craft::theme::CustomVariant::new::<craft::ui::buttons::button::ButtonStyleKey>(
        "retirecraft.rail-row",
        rail_row_look,
    ));

/// The look of [`RAIL_ROW`]: the ghost's, with control corners, no edge and no fill, so craft-ui draws nothing of the
/// row but its focus ring.
fn rail_row_look(tokens: &craft::theme::Tokens) -> craft::theme::VariantLook {
    let mut look = Variant::GHOST.resolve(tokens).radius(craft::theme::RadiusStep::Control);
    look.edge = None;
    let clear = Rgba::TRANSPARENT;
    (look.fill.rest, look.fill.hover, look.fill.pressed, look.fill.disabled) = (clear, clear, clear, clear);
    look
}

/// The views of a destination, in the order its tabs show them.
struct ViewTabs(&'static [View]);

impl DisplayOrder<View> for ViewTabs {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> View {
        self.0.get(at).copied().unwrap_or_default()
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|view| Cow::Borrowed(view.title()))
    }
}

impl ItemSource<View> for ViewTabs {}

/// What the view tabs drew: the strip, where F6 puts the focus, and the view picked this pass.
struct PickedTab {
    id: Id,
    view: Option<View>,
}

/// The tabs of `destination`'s views with `view` shown: craft-ui's strip of text tabs, the shown one underlined. The
/// strip is one Tab stop; the arrows move along it and Space or Enter shows the tab, as a strip does, and a tab says
/// it is a tab and whether it is the one shown.
fn view_tabs(ui: &mut Ui, destination: Destination, view: View) -> PickedTab {
    let name = trf("{destination} views", &[("destination", destination.title())]);
    let strip = TabStrip::new(name).id_salt(destination).kind(TabKind::Text).shown(view).show_items(
        ui,
        &ViewTabs(destination.views()),
        &mut |tab, _| Tab::new(tab.title()).id_salt(*tab),
    );
    let selected = strip.response.events.iter().find_map(|event| match event {
        CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => keys.last().copied(),
        _ => None,
    });
    let view = strip.picked.or(selected).filter(|picked| *picked != view);
    PickedTab { id: strip.response.response.id, view }
}

/// The widest of `texts` set as a button's label is in `ui`: the text a button whose words change keeps room for.
fn widest<'t>(ui: &Ui, texts: &'t [String]) -> &'t str {
    let env = Env::of(ui);
    let cx = StyleCx::of_env(ui.ctx(), &env);
    let width = |text: &String| cx.text_width(TypeRole::Label, text);
    texts.iter().max_by(|a, b| width(a).total_cmp(&width(b))).map_or("", String::as_str)
}

/// Takes this pass's F6 or Shift+F6 from egui's input: `Some(true)` forward, `Some(false)` back.
fn take_f6(ctx: &Context) -> Option<bool> {
    ctx.input_mut(|input| {
        if input.consume_key(Modifiers::SHIFT, Key::F6) {
            Some(false)
        } else if input.consume_key(Modifiers::NONE, Key::F6) {
            Some(true)
        } else {
            None
        }
    })
}

/// The region after `here`, or before it, in the F6 order, going round and passing over the regions not in `available`
/// (a closed panel, a region with no control); from no region, the first or the last available.
pub fn next_region(available: &[Region], here: Option<Region>, forward: bool) -> Option<Region> {
    let all = Region::ALL;
    let n = all.len();
    let at = here.and_then(|region| all.iter().position(|r| *r == region));
    (1..=n)
        .map(|step| match (at, forward) {
            (Some(at), true) => (at + step) % n,
            (Some(at), false) => (at + n - step) % n,
            (None, true) => step - 1,
            (None, false) => n - step,
        })
        .filter_map(|index| all.get(index).copied())
        .find(|region| available.contains(region))
}

/// The words of a question asked before the window closes or another household opens.
struct Words {
    scope: CloseScope,
    /// What it says when something is unsaved, before the lines of what else is dropped.
    unsaved: String,
    title: String,
    /// What it says when only work that Save does not write is dropped.
    dropping: String,
    /// The button that goes on, in that case.
    proceed: String,
}

/// The question before closing the window or opening another household, drawn in the dialog's own words: with
/// something unsaved, Save, Don't Save and Cancel; with only work dropped that Save does not write, `proceed` and
/// Cancel, since there is nothing to save. Each thing dropped is a line of its own.
fn ask_leaving(
    ui: &mut Ui,
    serial: u64,
    name: &str,
    words: &Words,
    dropped: &[String],
    unsaved: bool,
) -> Option<OpenAnswer> {
    if !unsaved && !dropped.is_empty() {
        let prompt = dropped
            .iter()
            .fold(StandardPrompt::custom(words.dropping.clone()), |prompt, line| prompt.paragraph(line.clone()));
        // The prompt keeps whether it is open under its place in the page: each showing gets a place of its own, so it
        // opens afresh, with the focus, whatever became of the one before.
        let answer = ui
            .push_id(("retirecraft.leaving.drops", serial), |ui| {
                prompt
                    .title(words.title.clone())
                    .button(PromptChoice::Proceed, words.proceed.clone())
                    .button(PromptChoice::Cancel, tr("Cancel"))
                    // Enter and Escape keep the work: dropping it takes a deliberate choice.
                    .default_choice(PromptChoice::Cancel)
                    .show(ui)
                    .answer
            })
            .inner?;
        return Some(if answer.choice == PromptChoice::Proceed { OpenAnswer::DontSave } else { OpenAnswer::Cancel });
    }
    let message = dropped.iter().fold(words.unsaved.clone(), |text, line| format!("{text}\n{line}"));
    let answer = ui
        .push_id(("retirecraft.leaving.unsaved", serial), |ui| {
            UnsavedChangesDialog::new(words.scope, name.to_owned()).message(message).show(ui).answer
        })
        .inner?;
    Some(match answer.answer {
        CloseAnswer::Save => OpenAnswer::Save,
        CloseAnswer::DontSave => OpenAnswer::DontSave,
        CloseAnswer::Cancel => OpenAnswer::Cancel,
    })
}

#[cfg(test)]
mod tests {
    use super::{HOUSEHOLDS_ICON, RailRow, show_rail_row};
    use craft::egui::{Event, Rect, Shape, vec2};
    use craft::ui::contract::Role;
    use craft::ui::runtime::env::in_room;
    use craft::ui::testing::Fixture;

    /// A name too long for its row is cut with an ellipsis, and shows whole in the button's tooltip, as craft-ui's own
    /// cut labels do (craft-libs CL-24). No built-in name is that long, so
    /// the row is given one here.
    #[test]
    fn a_rail_name_cut_to_its_row_shows_whole_in_the_tooltip() {
        let name = "A destination named at far greater length than any rail row can hold";
        // The row in a room the side menu's least width across, as the rail gives it in a window too narrow for the name.
        let mut window = Fixture::new(move |ui| {
            let room = Rect::from_min_size(ui.max_rect().min, vec2(200.0, 40.0));
            in_room(ui, room, |ui| show_rail_row(ui, &RailRow::new(name, HOUSEHOLDS_ICON, false, true)));
        });
        window.window(vec2(320.0, 120.0));
        window.idle(3);
        // A cut galley keeps its whole text and says it was cut.
        let painted: Vec<(String, bool)> = window
            .frame_shapes()
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text(text) => Some((text.galley.text().to_owned(), text.galley.elided)),
                _ => None,
            })
            .collect();
        assert!(painted.iter().any(|(text, cut)| text == name && *cut), "the name is cut: {painted:?}");
        // Under the pointer, once the tooltip's delay has passed, the whole name shows uncut.
        let row = window.by_role(Role::BUTTON).into_iter().next();
        let Some(row) = row else { panic!("the row shows") };
        window.frame(vec![Event::PointerMoved(row.center())]).advance(2.0).idle(3);
        let whole = window.frame_shapes().iter().any(|shape| match shape {
            Shape::Text(text) => text.galley.text() == name && !text.galley.elided,
            _ => false,
        });
        assert!(whole, "the tooltip shows the whole name");
    }
}
