//! The Entitlements section's view (docs/07 §11.2, §11.7 C1, C7, C9), at the foot of Assets and debts (#458): it reads
//! the [`EntitlementsModel`] and turns what the user does into [`EntitlementsIntent`]s, which it hands to the model once
//! the pass has drawn. It changes nothing itself. It moved here unchanged from the Income screen.

use super::data::EntitlementItem;
use super::entitlements::{EntitlementDraft, EntitlementsIntent, EntitlementsModel};
use super::fields::{
    Buffers, Folded, choice, field_key, form, pack_form_with, removal_question, required_text_field, text_field_at,
};
use super::income_view::{ask_remove_button, form_buttons, merged};
use crate::flat::{self, flat};
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use serde_json::Value;

/// The Entitlements section: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct EntitlementsSection {
    /// The view model.
    pub model: EntitlementsModel,
    buffers: Buffers,
    /// Whether the add form is open, so the focus goes back to its add button when it closes.
    adding: bool,
    /// Where the focus goes back to once the next pass has drawn: a question or a form closed.
    focus_back: Option<Back>,
}

/// The control the focus goes back to when a question or a form closes, or goes to when a form opens (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the entitlement shown, or, when it is gone, the add button.
    Remove,
    /// The add button.
    Add,
    /// The first field of the add form that has just opened.
    Form,
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) intents: Vec<EntitlementsIntent>,
    add_entitlement: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the add form drawn.
    first_field: Option<Id>,
}

/// What else the screen around the section has open: no two forms are open at once, and no two fields on the screen
/// share a name.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Beside {
    /// Another add form is open.
    pub(super) form_open: bool,
    /// Another item's details are chosen.
    pub(super) chosen: bool,
}

/// The key prefix of the new entitlement form's fields.
const NEW: &str = "+";

impl EntitlementsSection {
    /// Reads the household again, if it changed, before the pass draws.
    pub(super) fn begin(&mut self, shell: &ShellModel) {
        self.model.refresh(shell);
        self.buffers.sync(self.model.revision());
    }

    /// Whether the section has its add form open.
    pub(super) fn form_open(&self) -> bool {
        self.model.new_item().is_some()
    }

    /// Whether the section shows an entitlement's details, or would once its form closes.
    pub(super) fn chosen(&self) -> bool {
        self.model.selected_entitlement().is_some()
    }

    /// Draws the section: its heading, what the last change said, the list, and the add form, or the details of the
    /// entitlement shown, and a removal question.
    pub(super) fn draw(&mut self, ui: &mut Ui, beside: Beside, out: &mut Drawn) {
        outline::heading(ui, tr("Entitlements"));
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        self.entitlement_list(ui, beside, out);
        // An add form takes the place of the chosen item's details while it is open, so that no two fields on the
        // screen share a name (a new entitlement's "Name" beside the shown one's).
        if let Some(draft) = self.model.new_item().cloned() {
            self.add_entitlement(ui, &draft, out);
            if self.model.selected().is_some() || beside.chosen {
                Text::new(tr("The details of the item chosen show again once this form is closed."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
        } else if let Some(entitlement) = self.model.selected_entitlement().cloned() {
            if beside.form_open {
                Text::new(tr("The details of the item chosen show again once this form is closed."))
                    .shade(Shade::Muted)
                    .show(ui);
            } else {
                self.entitlement_detail(ui, &entitlement, out);
            }
        }
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the entitlement")) {
                Some(true) => out.intents.push(EntitlementsIntent::ConfirmRemove),
                Some(false) => out.intents.push(EntitlementsIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// Carries out what the user asked in the pass that drew `drawn`, and moves the focus as it asks (C9).
    pub(super) fn settle(&mut self, ctx: &Context, shell: &mut ShellModel, drawn: Drawn) {
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to the add button when the entitlement it was on is gone. A form opened last pass: the focus goes to
        // its first field, since the add button that opened it is no longer drawn (C9). A measuring run leaves it for
        // the real run, which makes the request (#212).
        let back = pass::take(ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add_entitlement),
            Back::Add => drawn.add_entitlement,
            Back::Form => drawn.first_field,
        });
        if let Some(id) = back {
            focus::request(ctx, FocusTarget::Id(id));
        }
        let opens_form = drawn.intents.iter().any(|i| matches!(i, EntitlementsIntent::OpenAddEntitlement));
        if opens_form {
            self.adding = true;
        }
        let closes_dialog = drawn
            .intents
            .iter()
            .any(|i| matches!(i, EntitlementsIntent::CancelRemove | EntitlementsIntent::ConfirmRemove));
        let closes_form =
            drawn.intents.iter().any(|i| matches!(i, EntitlementsIntent::CloseAdd | EntitlementsIntent::Add));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if closes_dialog {
            self.focus_back = Some(Back::Remove);
        }
        if opens_form && self.model.new_item().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form && self.model.new_item().is_none() && std::mem::take(&mut self.adding) {
            self.focus_back = Some(Back::Add);
        }
        pass::announce(ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn entitlement_list(&mut self, ui: &mut Ui, beside: Beside, out: &mut Drawn) {
        let model = &self.model;
        if model.entitlements().is_empty() {
            Text::new(tr("No entitlements yet.")).shade(Shade::Muted).show(ui);
        }
        for entitlement in model.entitlements() {
            let label = trf(
                "{name}: {kind}, paid to {owner}",
                &[
                    ("name", &entitlement.name),
                    ("kind", &model.kind_name(&entitlement.kind)),
                    ("owner", &model.person_name(&entitlement.owner)),
                ],
            );
            let on = model.selected() == Some(entitlement.id.as_str());
            if flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this entitlement's facts and the scenario's decisions about it."))
                    .show(ui)
            })
            .clicks
                > 0
            {
                out.intents.push(EntitlementsIntent::Select(entitlement.id.clone()));
            }
        }
        if model.new_item().is_none() && !beside.form_open && !model.kinds().is_empty() {
            let add = flat::icon_button(tr("Add an entitlement"), flat::ADD).show(ui);
            out.add_entitlement = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(EntitlementsIntent::OpenAddEntitlement);
            }
        }
    }

    fn add_entitlement(&mut self, ui: &mut Ui, draft: &EntitlementDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let (model, buffers) = (&self.model, &mut self.buffers);
        let prefix = field_key(NEW, 1);
        let (intents, first) = form(ui, 3, tr("New entitlement"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            let people: Vec<Entry<String>> =
                model.people().iter().map(|p| Entry::new(p.id.clone(), p.name.clone())).collect();
            if let Some(owner) = choice(ui, tr("Paid to"), draft.owner.clone(), &people) {
                next.owner = owner;
            }
            let kinds: Vec<Entry<String>> =
                model.kinds().iter().map(|k| Entry::new(k.id.clone(), model.kind_name(&k.id))).collect();
            if let Some(kind) = choice(ui, tr("Kind"), draft.kind.clone(), &kinds) {
                next.kind = kind;
            }
            let fields = model.kind(&draft.kind).map(|k| k.fields.clone()).unwrap_or_default();
            let pack = Value::Object(draft.pack.clone());
            let key = field_key(&format!("{prefix}/{}", draft.kind), 2);
            let folded = Folded::plain(tr("Advanced: new entitlement"));
            for (name, value) in pack_form_with(ui, &key, &fields, &pack, buffers, &currency, folded) {
                if value.is_null() {
                    next.pack.remove(&name);
                } else {
                    next.pack.insert(name, value);
                }
            }
            // The kind's decisions, given to every scenario. A required choice starts unmade: the add waits for it.
            let decisions = model.kind(&draft.kind).map(|k| k.policy_fields.clone()).unwrap_or_default();
            if model.has_scenarios() && !decisions.fields.is_empty() {
                let policy = Value::Object(draft.policy.clone());
                let key = field_key(&format!("{prefix}/{}", draft.kind), 3);
                let edits = form(ui, 4, tr("Decisions in every scenario"), |ui| {
                    Text::new(tr("Each scenario is given these; change them for one scenario once it is added."))
                        .shade(Shade::Muted)
                        .show(ui);
                    let folded = Folded::plain(tr("Advanced: decisions in every scenario"));
                    pack_form_with(ui, &key, &decisions, &policy, buffers, &currency, folded)
                });
                if let Value::Object(policy) = merged(&policy, edits) {
                    next.policy = policy;
                }
            }
            if next != *draft {
                intents.push(EntitlementsIntent::EditNew(next));
            }
            form_buttons(
                ui,
                tr("Add the entitlement"),
                &mut intents,
                (EntitlementsIntent::Add, EntitlementsIntent::CloseAdd),
            );
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn entitlement_detail(&mut self, ui: &mut Ui, entitlement: &EntitlementItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let prefix = format!("%{}", entitlement.id);
        let spec = self.model.kind(&entitlement.kind).cloned();
        let buffers = &mut self.buffers;
        let changed = form(ui, 2, &entitlement.name, |ui| {
            let mut next = entitlement.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &entitlement.name)
            {
                next.name = name;
            }
            if let Some(spec) = &spec {
                let folded = Folded::plain(tr("Advanced: about this entitlement"));
                let edits = pack_form_with(
                    ui,
                    &field_key(&prefix, 2),
                    &spec.fields,
                    &entitlement.pack,
                    buffers,
                    &currency,
                    folded,
                );
                if !edits.is_empty() {
                    next.pack = merged(&next.pack, edits);
                }
            }
            (next != *entitlement).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(EntitlementsIntent::UpdateEntitlement(next));
        }
        Text::new(trf(
            "Paid to {owner}. Kind: {kind}.",
            &[
                ("owner", &self.model.person_name(&entitlement.owner)),
                ("kind", &self.model.kind_name(&entitlement.kind)),
            ],
        ))
        .show(ui);
        Text::new(tr("To change who is paid or the kind, remove the entitlement and add it again."))
            .shade(Shade::Muted)
            .show(ui);
        if spec.is_none() {
            Notice::new(
                Tone::Warn,
                tr("The pack has no such entitlement kind, so its facts can't be shown.").to_owned(),
            )
            .show(ui);
        }
        if let Some(spec) = spec.filter(|s| !s.policy_fields.fields.is_empty())
            && self.model.scenario().is_some()
        {
            let heading =
                trf("{name} in {scenario}", &[("name", &entitlement.name), ("scenario", &self.model.scenario_name())]);
            let policy = self.model.entitlement_policy(&entitlement.id);
            // The decisions are the scenario's, so their fold is kept by it: one closed in a scenario is not carried
            // to another.
            let scenario = self.model.scenario().map(|s| s.id.clone()).unwrap_or_default();
            let buffers = &mut self.buffers;
            let changed = form(ui, 3, &heading, |ui| {
                let folded = Folded::plain(tr("Advanced: decisions in this scenario")).in_scope(&scenario);
                let edits = pack_form_with(
                    ui,
                    &field_key(&prefix, 3),
                    &spec.policy_fields,
                    &policy,
                    buffers,
                    &currency,
                    folded,
                );
                (!edits.is_empty()).then(|| merged(&policy, edits))
            });
            if let Some(pack) = changed {
                out.intents.push(EntitlementsIntent::SetEntitlementPolicy(entitlement.id.clone(), pack));
            }
        }
        let (remove, clicked) = ask_remove_button(ui, tr("Remove the entitlement…"));
        out.remove_button = Some(remove);
        if clicked {
            out.intents.push(EntitlementsIntent::AskRemove(entitlement.id.clone()));
        }
    }
}
