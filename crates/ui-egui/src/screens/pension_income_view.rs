//! A pension income's fields (#461), the view of [`super::pension_income`]'s draft: what the task they are in shows
//! them with comes in [`About`], so they know nothing of that task (#571).

use super::data::{EntitlementSpec, FieldSet};
use super::fields::{Buffers, Folded, choice_alerted, field_key, form, pack_form_with, text_field_at};
use super::pension_income::PensionIncomeDraft;
use crate::i18n::{tr, trf};
use crate::outline;
use craft::egui::Ui;
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What a pension income's fields are shown with, from the task they are in.
pub struct About<'a> {
    /// The key prefix the fields keep what is typed under: the task's for this pension income.
    pub prefix: &'a str,
    /// Whether the pension income exists, rather than being a new one's draft.
    pub existing: bool,
    /// Its kind, as the pack gives it; `None` for a kind the pack does not list.
    pub kind: Option<&'a EntitlementSpec>,
    /// Whom a new one can be paid to.
    pub owners: &'a [Entry<String>],
    /// The name of the person it is paid to.
    pub paid_to: &'a str,
    /// A problem with who it is paid to, said beside it.
    pub owner_alert: Option<&'a str>,
    /// Its kind's decisions, in every plan for a new one and in this plan for one chosen, when there are any to ask.
    pub decisions: Option<&'a FieldSet>,
    /// Why each decision is not yet answered, by the field's name, once a confirm was refused for it.
    pub alerts: BTreeMap<String, String>,
    /// The plan shown, by its id and its name.
    pub plan: (&'a str, &'a str),
    /// The currency of the household's money.
    pub currency: &'a str,
}

/// A pension income's fields (#461): its name; who it is paid to, chosen for a new one and fixed once it is added; its
/// kind's facts, the advanced ones in a fold; and its kind's decisions, in every plan for a new one and in this plan for
/// one chosen. Each committed edit is put into `next`.
pub fn fields(
    ui: &mut Ui,
    buffers: &mut Buffers,
    about: &About<'_>,
    draft: &PensionIncomeDraft,
    next: &mut PensionIncomeDraft,
) {
    let prefix = about.prefix;
    let existing = about.existing;
    let currency = about.currency.to_owned();
    if let (Some(name), _) = text_field_at(ui, tr("Name"), buffers, &field_key(prefix, 1), &draft.name) {
        next.name = name;
    }
    if existing {
        Text::new(trf("Paid to {owner}", &[("owner", about.paid_to)])).show(ui);
        Text::new(tr("To change who is paid or the kind, remove the pension income and add it again."))
            .shade(Shade::Muted)
            .show(ui);
    } else if let (Some(owner), _) = choice_alerted(
        ui,
        tr("Paid to"),
        draft.owner.clone(),
        about.owners,
        about.owner_alert.map(str::to_owned).as_ref(),
    ) {
        next.owner = owner;
    }
    let kind = about.kind;
    if kind.is_none() {
        let why = tr("The pack has no such pension-income kind, so its facts can't be shown.");
        Notice::new(Tone::Warn, why.to_owned()).show(ui);
    }
    let fields = kind.map(|k| k.fields.clone()).unwrap_or_default();
    let pack = Value::Object(draft.pack.clone());
    let key = field_key(&format!("{prefix}/{}", draft.kind), 4);
    let title = if existing { tr("Advanced: about this pension income") } else { tr("Advanced: new pension income") };
    put_edits(&mut next.pack, pack_form_with(ui, &key, &fields, &pack, buffers, &currency, Folded::plain(title)));
    // Its decisions: a required one starts unanswered, and the confirm waits for it and says so beside it.
    let Some(decisions) = about.decisions else { return };
    let policy = Value::Object(draft.policy.clone());
    let key = field_key(&format!("{prefix}/{}", draft.kind), 8);
    for (name, why) in &about.alerts {
        buffers.alert(&format!("{key}/{name}"), why.clone());
    }
    let plan = about.plan;
    let (heading, help, fold, scope) = if existing {
        (
            trf("Decisions in {plan}", &[("plan", plan.1)]),
            tr("A change here applies to this plan only."),
            tr("Advanced: decisions in this plan"),
            plan.0,
        )
    } else {
        (
            tr("Decisions in every plan").to_owned(),
            tr("Each plan is given these for the pension income."),
            tr("Advanced: decisions in every plan"),
            "",
        )
    };
    // The decisions in this plan are the plan's, so their fold is kept by it: one closed in a plan is not carried to
    // another.
    let edits = form(ui, outline::SUBSECTION_LEVEL + 1, &heading, |ui| {
        Text::new(help).shade(Shade::Muted).show(ui);
        pack_form_with(ui, &key, decisions, &policy, buffers, &currency, Folded::plain(fold).in_scope(scope))
    });
    put_edits(&mut next.policy, edits);
}

/// Puts a pack form's committed edits into `values`: an emptied or hidden field is taken out.
fn put_edits(values: &mut Map<String, Value>, edits: Vec<(String, Value)>) {
    for (name, value) in edits {
        if value.is_null() {
            values.remove(&name);
        } else {
            values.insert(name, value);
        }
    }
}
