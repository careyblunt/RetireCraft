//! What passes on death (uk.md §6) through `on_death`, and how an inherited pension is then
//! taxed. The age test is 75 at death (§6.1), reached in the month of the 75th birthday (§1 point
//! 3, §9 Q11).

use retirecraft_core::model::account::Role;
use retirecraft_core::model::plan::Plan;
use retirecraft_core::{
    AccountView, Character, IncomeParts, PackData, PackState, PeriodCtx, PersonId, Rules, Succession, YearMonth,
};
use retirecraft_juris_uk::rules::UkState;
use serde_json::{Value, json};

use crate::fixture::{account, date, entitlement, person, plan, prepared, workplace_pension};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

/// A couple: "a", born 15 May 1960, who dies at `dies_at`, and "b", born 1962, who survives.
fn couple(dies_at: u8, b_has_isa: bool) -> Plan {
    let mut a = person("a", date(1960, 5, 15));
    a.policy.life_expectancy_age = dies_at;
    let mut p = plan(Some("eng"), vec![a, person("b", date(1962, 3, 1))]);
    p.accounts = vec![
        workplace_pension("dc", "a"),
        account("isa", "a", "uk.isa", Role::TaxFreeWrapper, json!({}), json!({})),
        account("lisa", "a", "uk.lifetime_isa", Role::TaxFreeWrapper, json!({}), json!({})),
        account("cash", "a", "uk.cash", Role::Cash, json!({}), json!({})),
    ];
    if b_has_isa {
        p.accounts.push(account("isa-b", "b", "uk.isa", Role::TaxFreeWrapper, json!({}), json!({})));
    }
    p
}

struct View {
    id: String,
    owner: String,
    kind: String,
    role: Role,
    pack: PackData,
}

impl View {
    fn new(id: &str, owner: &str, kind: &str, role: Role, pack: Value) -> Self {
        Self { id: id.to_owned(), owner: owner.to_owned(), kind: kind.to_owned(), role, pack: PackData(pack) }
    }

    fn view(&self) -> AccountView<'_> {
        AccountView {
            id: &self.id,
            owner: &self.owner,
            kind: &self.kind,
            role: self.role,
            balance: 50_000.0,
            cost_basis: None,
            pack: &self.pack,
        }
    }
}

fn views(p: &Plan) -> Vec<View> {
    p.accounts
        .iter()
        .map(|a| View::new(&a.account.id, &a.account.owner, &a.account.kind, a.account.role, a.account.pack.0.clone()))
        .collect()
}

/// The year of the death.
fn ctx<'a>(year: i32, alive: &'a [PersonId], state: &'a PackState) -> PeriodCtx<'a> {
    PeriodCtx {
        period: 8,
        tax_year: year,
        start: ym(year, 4),
        end: ym(year + 1, 4),
        fraction: 1.0,
        region: Some("eng"),
        alive,
        state,
    }
}

fn succession<'a>(changes: &'a [(String, Succession)], id: &str) -> Option<&'a Succession> {
    changes.iter().find(|(a, _)| a == id).map(|(_, s)| s)
}

fn amount(parts: &IncomeParts, character: &Character) -> f64 {
    parts.parts.iter().filter(|(_, c, _)| c == character).map(|(_, _, a)| a).sum()
}

/// `on_death` for "a" in the tax year `year`, and the rules.
fn die(
    p: &Plan,
    year: i32,
) -> Result<(Box<dyn Rules>, retirecraft_core::SurvivorChanges), Vec<retirecraft_core::Issue>> {
    let r = prepared(p)?;
    let state = r.initial_state();
    let alive = vec!["a".to_owned(), "b".to_owned()];
    let all = views(p);
    let accts: Vec<AccountView> = all.iter().map(View::view).collect();
    let changes = r.on_death(&ctx(year, &alive, &state), &"a".to_owned(), &accts);
    Ok((r, changes))
}

/// A withdrawal by the survivor "b" from the inherited pension, as it was retitled.
fn draw_inherited(r: &dyn Rules, change: &Succession, gross: f64) -> Option<(IncomeParts, PackState)> {
    let Succession::Retitle { owner, kind, pack, .. } = change else { return None };
    assert_eq!(owner, "b");
    assert_eq!(kind, "uk.beneficiary_drawdown");
    let inherited = View::new("dc", "b", kind, Role::PreTaxPension, pack.0.clone());
    let mut state = r.initial_state();
    let alive = vec!["b".to_owned()];
    let parts = r.characterise(&ctx(2040, &alive, &state), &inherited.view(), gross);
    r.apply(&mut state, &parts.effects);
    Some((parts, state))
}

#[test]
fn a_death_before_75_leaves_the_survivor_a_tax_free_beneficiary_s_drawdown() {
    // §6.2: a beneficiary's drawdown from a member who died under 75 is tax-free [S61; S65], and
    // its payments never trigger the MPAA [S56]. Born May 1960, dying at 74 in May 2034.
    let p = couple(74, true);
    let (r, changes) = die(&p, 2034).unwrap();
    let change = succession(&changes.accounts, "dc").unwrap();
    assert_eq!(
        change,
        &Succession::Retitle {
            owner: "b".to_owned(),
            kind: "uk.beneficiary_drawdown".to_owned(),
            pack: PackData(json!({ "tax_free": true })),
            cost_basis: None,
        }
    );
    let (parts, state) = draw_inherited(r.as_ref(), change, 10_000.0).unwrap();
    assert_eq!(amount(&parts, &Character::TaxFree), 10_000.0);
    assert_eq!(amount(&parts, &Character::PensionTaxable), 0.0);
    assert!(!state.get::<UkState>().unwrap().mpaa_triggered.contains_key("b"));
}

#[test]
fn a_death_at_75_or_over_leaves_a_beneficiary_s_drawdown_taxed_as_the_survivor_s_pension() {
    // §6.2: from 75 a beneficiary's drawdown is the beneficiary's taxable pension income [S61;
    // S65], still no MPAA trigger [S56]. Dying at 75 means in May 2035, the month of the 75th
    // birthday, which counts as reached (§9 Q11).
    let p = couple(75, true);
    let (r, changes) = die(&p, 2035).unwrap();
    let change = succession(&changes.accounts, "dc").unwrap();
    let (parts, state) = draw_inherited(r.as_ref(), change, 10_000.0).unwrap();
    assert_eq!(amount(&parts, &Character::PensionTaxable), 10_000.0);
    assert_eq!(amount(&parts, &Character::TaxFree), 0.0);
    assert!(!state.get::<UkState>().unwrap().mpaa_triggered.contains_key("b"));
}

#[test]
fn isas_pass_into_the_survivor_s_isa_without_a_lifetime_isa_charge() {
    // §6.3, §6.4: the deceased's ISAs pass as an additional permitted subscription, which uses
    // none of the survivor's own limit; a Lifetime ISA passes on death with no charge [S93], so
    // it joins the ISA rather than staying a Lifetime ISA.
    let (_, changes) = die(&couple(74, true), 2034).unwrap();
    assert_eq!(succession(&changes.accounts, "isa"), Some(&Succession::MoveInto("isa-b".to_owned())));
    assert_eq!(succession(&changes.accounts, "lisa"), Some(&Succession::MoveInto("isa-b".to_owned())));
    let passed = changes.warnings.iter().find(|w| w.code == "uk.isa_passed_as_additional_subscription").unwrap();
    assert_eq!(passed.data["additional_permitted_subscription"], json!(100_000.0));

    // With no ISA of their own, the survivor gets the deceased's as an ISA.
    let (_, changes) = die(&couple(74, false), 2034).unwrap();
    for id in ["isa", "lisa"] {
        let Some(Succession::Retitle { owner, kind, .. }) = succession(&changes.accounts, id) else {
            panic!("{id} is retitled")
        };
        assert_eq!((owner.as_str(), kind.as_str()), ("b", "uk.isa"));
    }
}

#[test]
fn every_account_of_the_deceased_is_listed_and_no_other() {
    // docs/07 §6.1: a pack test checks none is missing.
    let p = couple(74, true);
    let (_, changes) = die(&p, 2034).unwrap();
    let mut listed: Vec<&str> = changes.accounts.iter().map(|(a, _)| a.as_str()).collect();
    listed.sort_unstable();
    assert_eq!(listed, vec!["cash", "dc", "isa", "lisa"]);
}

#[test]
fn the_state_pension_stops_at_death_and_a_db_pension_passes_its_fraction() {
    // §11.7: the State Pension is the person's own; §12.6: the scheme's survivor's fraction.
    let mut p = couple(80, true);
    p.entitlements.push(entitlement(
        "sp",
        "a",
        "uk.state_pension",
        json!({ "basis": "forecast", "weekly_forecast": 200.0 }),
        json!({ "uprating": "prices" }),
    ));
    p.entitlements.push(entitlement(
        "db",
        "a",
        "uk.defined_benefit",
        json!({ "annual_pension": 8_000.0, "normal_pension_age": 65, "revaluation": "none", "indexation": "prices",
                "survivor_fraction": 0.5 }),
        json!({ "lump_sum": "none" }),
    ));
    let out = prepared(&p).unwrap().entitlement_streams();
    for s in out.streams.iter().filter(|s| s.id.starts_with("sp")) {
        assert_eq!(s.survivor_percentage, None, "{}", s.id);
    }
    let db = out.streams.iter().find(|s| s.id == "db").unwrap();
    assert_eq!(db.survivor_percentage, Some(0.5));
}

#[test]
fn a_general_investment_account_passes_with_its_cost_basis_reset_to_its_value() {
    // §14.2 [S107 s.62(1)], §8 S12 (C8): the survivor acquires it at its market value at death, so
    // it is retitled with the basis set to its balance, not moved into an account whose basis
    // would be added to.
    let mut p = couple(74, true);
    p.accounts.push(account("gia", "a", "uk.gia", Role::Taxable, json!({}), json!({})));
    let (_, changes) = die(&p, 2034).unwrap();
    let Some(Succession::Retitle { owner, kind, cost_basis, .. }) = succession(&changes.accounts, "gia") else {
        panic!("the account is retitled")
    };
    assert_eq!((owner.as_str(), kind.as_str()), ("b", "uk.gia"));
    // The views in this test hold £50,000 each.
    assert_eq!(*cost_basis, Some(50_000.0));
    // Nothing is left undone to name.
    assert!(!changes.warnings.iter().any(|w| w.code == "uk.death_rules_not_applied"));
}
