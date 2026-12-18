//! The Settings tab of Preferences: its view (docs/07 §11.2 "Settings", §11.7 C1, C7, C9; #563). Four panels, each a
//! group of settings with its icon and title, two to a row where the window is wide enough and one to a row where it is
//! not: language and region, with the household's currency as one line; appearance, the theme and "Patterns on charts"
//! (#556); updates and privacy; and AI agents, with how to connect one in a fold. It reads the [`SettingsModel`] and
//! turns what the user does into [`SettingsIntent`]s; it changes nothing itself.

use super::settings::{AUTO, LANGUAGE_VARIABLE, REGION_VARIABLE, SettingsIntent, SettingsModel, Theme};
use crate::flat;
use crate::format::money;
use crate::i18n::{tr, trf};
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use craft::behavior::{ColumnWidth, IconId};
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{
    Bind, Entry, Gap, LeastWidth, Pad, Props as _, Scroll, Show as _, ShowContainer as _, Sizing,
};
use craft::ui::display::{Shade, Text};
use craft::ui::form::{Field, Help};
use craft::ui::layout::CellAlign;
use craft::ui::layout_components::{Grid, Stack};
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Env;
use craft::ui::sections::Section;
use craft::ui::text::TextField;
use retirecraft_money::Style;

/// The command an agent's client runs, which is a command and not a translation.
const MCP_COMMAND: &str = "retirecraft-cli mcp --automation-read-root <folder> --automation-write-root <folder>";

/// The icon of the Language and region panel.
const LANGUAGE_ICON: IconId = IconId::new("globe");
/// The icon of the Appearance panel.
const APPEARANCE_ICON: IconId = IconId::new("palette");
/// The icon of the Updates and privacy panel.
const UPDATES_ICON: IconId = IconId::new("refresh");
/// The icon of the AI agents panel.
const AGENTS_ICON: IconId = IconId::new("sparkles");

/// The panels' columns: two where two fit, else one.
const ONE: &[ColumnWidth] = &[ColumnWidth::fill(1.0)];
const TWO: &[ColumnWidth] = &[ColumnWidth::fill(1.0), ColumnWidth::fill(1.0)];

/// The panels, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    LanguageAndRegion,
    Appearance,
    Updates,
    Agents,
}

impl Group {
    const ALL: [Group; 4] = [Group::LanguageAndRegion, Group::Appearance, Group::Updates, Group::Agents];

    /// The panel's title and icon.
    fn panel(self) -> Panel {
        let (title, icon) = match self {
            Group::LanguageAndRegion => (tr("Language and region"), LANGUAGE_ICON),
            Group::Appearance => (tr("Appearance"), APPEARANCE_ICON),
            Group::Updates => (tr("Updates and privacy"), UPDATES_ICON),
            Group::Agents => (tr("AI agents"), AGENTS_ICON),
        };
        Panel::new(title).icon(icon)
    }
}

/// The Settings screen: its view model and the region as typed.
#[derive(Default)]
pub struct SettingsScreen {
    /// The view model.
    pub model: SettingsModel,
    /// The region field's text, kept between frames until it commits.
    region: Option<String>,
    /// The saved region the field's text was last taken from.
    region_from: String,
}

impl SettingsScreen {
    /// Shows the screen over the shell's household, and carries out what the user asked.
    pub fn show(&mut self, ui: &mut Ui, shell: &ShellModel) {
        self.model.refresh(shell);
        let saved = self.model.prefs().region.clone();
        // A region saved since the field was filled, by this screen or another way, replaces what the field shows,
        // unless the field holds text that was refused, which stays until it is typed again.
        if self.region.is_none() || (saved != self.region_from && self.model.region_problem().is_none()) {
            self.region = Some(saved.clone());
            self.region_from = saved;
        }
        let mut shown = Stack::new()
            .pad(Pad::Page)
            .gap(Gap::Section)
            .scroll(Scroll::vertical())
            .show(ui, |ui, _| self.page(ui, shell));
        // The body may run twice in a pass: what the real run asked for is what counts.
        let intents = shown.settle(|_, intents| std::mem::take(intents)).unwrap_or_default();
        for intent in intents {
            if intent == SettingsIntent::CopyAgentCommand {
                ui.ctx().copy_text(MCP_COMMAND.to_owned());
            }
            self.model.apply(intent, shell);
        }
        // A measuring run makes no announcement and leaves them for the real run.
        pass::announce(ui.ctx(), || self.model.take_announcements());
    }

    /// The page: the four panels, two to a row where two fit, each row as high as its taller panel; what the user
    /// asked.
    fn page(&mut self, ui: &mut Ui, shell: &ShellModel) -> Vec<SettingsIntent> {
        let mut intents = Vec::new();
        // The grid takes the whole width it is given, else a measuring run sizes its columns from the panels' own width.
        let room = ui.available_width();
        if room.is_finite() {
            ui.set_min_width(room);
        }
        let tokens = Env::of(ui).tokens.clone();
        let (least, gap) = (LeastWidth::Dialog.points(&tokens), tokens.space.gap.section);
        let columns = if ui.available_width() >= 2.0 * least + gap { 2 } else { 1 };
        let id = ui.scope_id().with("settings-panel-heights").with(columns);
        let kept: Vec<f32> = ui.ctx().data(|d| d.get_temp::<Vec<f32>>(id)).unwrap_or_default();
        let mut heights = vec![0.0_f32; Group::ALL.len().div_ceil(columns)];
        let layout = if columns == 2 { TWO } else { ONE };
        Grid::new(layout).sizing(Sizing::FillWidth).cells(CellAlign::Top).gap(Gap::Section).show(ui, |ui, _| {
            for (at, group) in Group::ALL.into_iter().enumerate() {
                let row = at / columns;
                let mut panel = group.panel();
                // Side by side, a panel is as high as the taller of its row, as the last pass measured them.
                if columns > 1
                    && let Some(height) = kept.get(row).copied().filter(|h| *h > 0.0)
                {
                    panel = panel.least_height(height);
                }
                let (asked, natural) = panel.show_measured(ui, |ui| {
                    let mut asked = Vec::new();
                    match group {
                        Group::LanguageAndRegion => self.language_and_region(ui, &mut asked),
                        Group::Appearance => self.appearance(ui, &mut asked),
                        Group::Updates => self.updates(ui, shell, &mut asked),
                        Group::Agents => agents(ui, &mut asked),
                    }
                    asked
                });
                intents.extend(asked.unwrap_or_default());
                if let Some(tallest) = heights.get_mut(row) {
                    *tallest = tallest.max(natural);
                }
            }
        });
        // A height that changed is the panels' next pass's: the window draws again to give it them (as the task tiles
        // do, until craft-libs gives a grid with equal heights, CL-29).
        let moved = kept.len() != heights.len() || kept.iter().zip(&heights).any(|(was, now)| (was - now).abs() > 0.5);
        if columns > 1 && pass::real(ui.ctx()) && moved {
            ui.ctx().data_mut(|d| d.insert_temp(id, heights));
            ui.ctx().request_discard("the settings panels' row heights changed");
        }
        intents
    }

    /// Language and region: two settings, neither set from the other (§12.1, R15), and the household's currency as a
    /// line, shown and not changed, for it belongs to the household.
    fn language_and_region(&mut self, ui: &mut Ui, intents: &mut Vec<SettingsIntent>) {
        let entries: Vec<Entry<String>> =
            self.model.languages().into_iter().map(|(tag, name)| Entry::new(tag, name)).collect();
        let mut language = self.model.language_key();
        let label = tr("Language");
        let out = Field::new(label)
            .help(Help::Text(tr("The words of the interface. Amounts and dates are not changed.").into()))
            .show(ui, |ui, _| Select::new(label, Bind::bound(&mut language), &entries).show(ui));
        if let Some(tag) = out.inner.and_then(|o| o.events.committed().cloned()) {
            intents.push(SettingsIntent::SetLanguage(tag));
        }
        let run = self.model.run().clone();
        if let Some(used) = &run.language {
            run_note(ui, used, LANGUAGE_VARIABLE);
        }

        // craft-libs CL-34: craft-i18n gives no list of the regions it can format, with their names, so the region is
        // typed as a tag. Undo: a list of regions by name, "Follow the system (…)" first and "Other…" last.
        let label = tr("Region");
        let help = match self.model.region_problem() {
            Some(problem) => Help::Status(Tone::Bad, problem.to_owned().into()),
            None => Help::Text(
                trf(
                    "A region code such as {british} or {american}, or {auto} to follow the system ({system}). It applies when you press Enter or leave the box.",
                    &[
                        ("british", "en-GB"),
                        ("american", "en-US"),
                        ("auto", AUTO),
                        ("system", &SettingsModel::system_region()),
                    ],
                )
                .into(),
            ),
        };
        let text = self.region.get_or_insert_with(String::new);
        let out = Field::new(label).help(help).show(ui, |ui, _| TextField::new(label, Bind::bound(text)).show(ui));
        if let Some(typed) = out.inner.and_then(|o| o.events.committed().cloned()) {
            intents.push(SettingsIntent::SetRegion(typed));
        }
        if let Some(used) = &run.region {
            run_note(ui, used, REGION_VARIABLE);
        }
        let number = self.model.number_example();
        let example = match self.model.currency() {
            Some(Ok(found)) => trf(
                "Numbers look like {number} and amounts like {amount}.",
                &[("number", &number), ("amount", &money(&found.code, 1_234_567.89, Style::Full))],
            ),
            _ => trf("Numbers look like {number}.", &[("number", &number)]),
        };
        Text::new(example).show(ui);
        currency(ui, &self.model);
    }

    /// Appearance: the theme, and whether the charts' fills carry patterns (#556).
    fn appearance(&mut self, ui: &mut Ui, intents: &mut Vec<SettingsIntent>) {
        let entries: Vec<Entry<Theme>> = Theme::ALL.iter().map(|theme| Entry::new(*theme, theme.title())).collect();
        let mut theme = self.model.prefs().theme;
        let label = tr("Theme");
        let out = Field::new(label)
            .help(Help::Text(tr("Light, dark, or the system's light or dark mode.").into()))
            .show(ui, |ui, _| Select::new(label, Bind::bound(&mut theme), &entries).show(ui));
        if let Some(theme) = out.inner.and_then(|o| o.events.committed().copied()) {
            intents.push(SettingsIntent::SetTheme(theme));
        }
        if let Some(used) = self.model.run().theme {
            launch_note(
                ui,
                trf("This window started in {theme}, from its launch settings.", &[("theme", used.title())]),
            );
        }

        let mut patterns = self.model.prefs().patterns;
        let help = tr(
            "Adds a hatched pattern to each part of a chart, so the parts can be told apart without relying on colour.",
        );
        // The label names the box from the label column and the help sits under it, as on the other fields.
        let out = Field::new(tr("Patterns on charts"))
            .help(Help::Text(help.into()))
            .show(ui, |ui, _| Checkbox::new(Bind::bound(&mut patterns)).show(ui));
        if let Some(on) = out.inner.and_then(|o| o.events.committed().copied()) {
            intents.push(SettingsIntent::SetPatterns(on));
        }
        if let Some(used) = self.model.run().patterns {
            let note = if used {
                tr("This window started with patterns on charts, from its launch settings.")
            } else {
                tr("This window started without patterns on charts, from its launch settings.")
            };
            launch_note(ui, note.to_owned());
        }
    }

    /// Updates and privacy: the version, and the update check, which runs only when asked for (R16).
    fn updates(&mut self, ui: &mut Ui, shell: &ShellModel, intents: &mut Vec<SettingsIntent>) {
        match self.model.about(shell) {
            Ok(about) => {
                Text::new(trf(
                    "RetireCraft {version} (engine {engine})",
                    &[("version", &about.version), ("engine", &about.engine_version)],
                ))
                .show(ui);
            }
            Err(why) => {
                Notice::new(Tone::Bad, trf("The version could not be read: {why}", &[("why", why)])).show(ui);
            }
        }
        let check = flat::icon_button(tr("Check for updates"), flat::AGAIN)
            .description(tr("Asks whether a newer release of RetireCraft exists."))
            .show(ui);
        if check.clicks > 0 {
            intents.push(SettingsIntent::CheckForUpdates);
        }
        if let Some(status) = self.model.update_status() {
            Text::new(status.to_owned()).show(ui);
        }
        Text::new(tr(
            "RetireCraft uses the network only to check for updates, and only when you ask. It sends no telemetry.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    }
}

/// Says that this run uses `used` in place of the saved setting above, because `variable` chose it.
fn run_note(ui: &mut Ui, used: &str, variable: &str) {
    Text::new(trf(
        "This run uses {value}, set by {variable} when the app started. The setting above is the saved one; changing it here uses it from now on.",
        &[("value", used), ("variable", variable)],
    ))
    .shade(Shade::Muted)
    .show(ui);
}

/// Says what the window started with in place of the saved setting above, in muted type.
fn launch_note(ui: &mut Ui, note: String) {
    Text::new(note).shade(Shade::Muted).show(ui);
}

/// The household's currency, one muted line: shown, not changed, for it belongs to the household (§12.1).
fn currency(ui: &mut Ui, model: &SettingsModel) {
    match model.currency() {
        None => {
            Text::new(tr("No household is open, so there is no currency to show.")).shade(Shade::Muted).show(ui);
        }
        Some(Ok(found)) => {
            Text::new(trf(
                "{household} plans in {currency}. A household's currency is set when it is created.",
                &[("household", &found.household), ("currency", &found.code)],
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        Some(Err(why)) => {
            Notice::new(Tone::Bad, trf("The household's currency could not be read: {why}", &[("why", why)])).show(ui);
        }
    }
}

/// AI agents: one line, and how to connect one in a fold that starts closed: the command, which can be copied, and the
/// folders it may use, which are given each time it starts.
fn agents(ui: &mut Ui, intents: &mut Vec<SettingsIntent>) {
    Text::new(tr("An AI agent can use RetireCraft through its MCP server, limited to folders you name.")).show(ui);
    Section::new(tr("How to connect an agent")).id_salt("settings_agents").initially_open(false).show(ui, |ui, _| {
        Text::new(tr("The agent's client starts the server with this command:")).show(ui);
        Text::new(MCP_COMMAND).show(ui);
        let copy = flat::icon_button(tr("Copy the command"), flat::COPY)
            .description(tr("Puts the command on the clipboard, to paste into the agent's client."))
            .show(ui);
        if copy.clicks > 0 {
            intents.push(SettingsIntent::CopyAgentCommand);
        }
        Text::new(tr(
            "The agent may read files only inside the read folder and write files only inside the write folder, and the server refuses to start without both. The folders are given each time the server starts, not here, and the window itself does not let agents in.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    });
}
