//! The Settings screen's view (docs/07 §11.2 "Settings", §11.7 C1, C7, C9): language, region, the household's currency,
//! theme, updates and agents, one section each. It reads the [`SettingsModel`] and turns what the user does into
//! [`SettingsIntent`]s; it changes nothing itself.

use super::settings::{AUTO, LANGUAGE_VARIABLE, REGION_VARIABLE, SettingsIntent, SettingsModel, THEME_VARIABLE, Theme};
use crate::format::money;
use crate::i18n::{tr, trf};
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::Ui;
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::form::{Field, Help};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use craft::ui::text::TextField;
use retirecraft_money::Style;

/// The command an agent's client runs, which is a command and not a translation.
const MCP_COMMAND: &str = "retirecraft-cli mcp --automation-read-root <folder> --automation-write-root <folder>";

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
            self.model.apply(intent, shell);
        }
        // A measuring run makes no announcement and leaves them for the real run.
        pass::announce(ui.ctx(), || self.model.take_announcements());
    }

    /// The page; what the user asked.
    fn page(&mut self, ui: &mut Ui, shell: &ShellModel) -> Vec<SettingsIntent> {
        let mut intents = Vec::new();
        self.language_and_region(ui, &mut intents);
        currency(ui, &self.model);
        self.theme(ui, &mut intents);
        self.updates(ui, shell, &mut intents);
        agents(ui);
        intents
    }

    /// Language and region: two settings, neither set from the other (§12.1, R15).
    fn language_and_region(&mut self, ui: &mut Ui, intents: &mut Vec<SettingsIntent>) {
        Text::new(tr("Language and region")).role(TypeRole::Heading).show(ui);
        Text::new(tr("Language, region and currency are separate settings: changing one never changes another."))
            .shade(Shade::Muted)
            .show(ui);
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

        let label = tr("Region");
        let help = match self.model.region_problem() {
            Some(problem) => Help::Status(Tone::Bad, problem.to_owned().into()),
            None => Help::Text(
                trf(
                    "How numbers and dates are written: a locale tag such as en-GB, or {auto} to follow the system ({system}). Press Enter to apply.",
                    &[("auto", AUTO), ("system", &SettingsModel::system_region())],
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
        Text::new(trf("A number in this region: {example}", &[("example", &self.model.number_example())])).show(ui);
    }

    /// The theme.
    fn theme(&mut self, ui: &mut Ui, intents: &mut Vec<SettingsIntent>) {
        Text::new(tr("Appearance")).role(TypeRole::Heading).show(ui);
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
            run_note(ui, used.title(), THEME_VARIABLE);
        }
    }

    /// Updates: the version, and the update check, which runs only when asked for (R16).
    fn updates(&mut self, ui: &mut Ui, shell: &ShellModel, intents: &mut Vec<SettingsIntent>) {
        Text::new(tr("Updates")).role(TypeRole::Heading).show(ui);
        match self.model.about(shell) {
            Ok(about) => {
                Text::new(trf(
                    "This is RetireCraft {version}, with engine {engine}.",
                    &[("version", &about.version), ("engine", &about.engine_version)],
                ))
                .show(ui);
            }
            Err(why) => {
                Notice::new(Tone::Bad, trf("The version could not be read: {why}", &[("why", why)])).show(ui);
            }
        }
        Text::new(tr(
            "The update check is the only thing RetireCraft would ever use the network for, and only when you ask. RetireCraft sends no telemetry.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        let check = Button::new(tr("Check for updates"))
            .description(tr("Asks whether a newer release of RetireCraft exists."))
            .show(ui);
        if check.clicks > 0 {
            intents.push(SettingsIntent::CheckForUpdates);
        }
        if let Some(status) = self.model.update_status() {
            Text::new(status.to_owned()).show(ui);
        }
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

/// The household's currency: shown, not changed, for it belongs to the household (§12.1).
fn currency(ui: &mut Ui, model: &SettingsModel) {
    Text::new(tr("Currency")).role(TypeRole::Heading).show(ui);
    match model.currency() {
        None => {
            Text::new(tr("No household is open, so there is no currency to show.")).show(ui);
        }
        Some(Ok(found)) => {
            Text::new(trf(
                "{household} plans in {currency}. An amount in this region: {example}",
                &[
                    ("household", &found.household),
                    ("currency", &found.code),
                    ("example", &money(&found.code, 1_234_567.89, Style::Full)),
                ],
            ))
            .show(ui);
            Text::new(tr(
                "The currency belongs to the household and is chosen when the household is created. It can't be changed here, and it is never taken from the region or the language.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        Some(Err(why)) => {
            Notice::new(Tone::Bad, trf("The household's currency could not be read: {why}", &[("why", why)])).show(ui);
        }
    }
}

/// Agents: how an agent reaches RetireCraft, and the folders it may use, which are given each time it starts.
fn agents(ui: &mut Ui) {
    Text::new(tr("Agents")).role(TypeRole::Heading).show(ui);
    Text::new(trf(
        "An AI agent uses RetireCraft through its MCP server, which the agent's client starts with {command}. The agent may read files only inside the read folder and write files only inside the write folder, and the server refuses to start without both.",
        &[("command", MCP_COMMAND)],
    ))
    .show(ui);
    Text::new(tr(
        "The folders are given each time the server starts. They can't be chosen here yet, and the window itself does not let agents in.",
    ))
    .shade(Shade::Muted)
    .show(ui);
}
