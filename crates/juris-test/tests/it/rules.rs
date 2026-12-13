//! The hooks other than tax: characterisation, conversion, contributions, access, entitlements
//! and what the pack offers.

use retirecraft_core::model::account::Role;
use retirecraft_core::model::policy::{AnnuityAmount, AnnuityEvent, Escalation};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::StreamBoundary;
use retirecraft_core::{
    Access, AccountView, Character, ContributionRequest, Jurisdiction, PackData, PropertySale, PropertyUse,
    TargetScope, YearMonth,
};
use retirecraft_flat::FlatPack;
use serde_json::json;

use crate::fixture::{ctx, entitlement, figures, income, people, plan, rules_at};

struct Owned {
    id: String,
    owner: String,
    kind: String,
    pack: PackData,
}

impl Owned {
    fn new(id: &str, owner: &str, kind: &str) -> Self {
        Self { id: id.to_owned(), owner: owner.to_owned(), kind: kind.to_owned(), pack: PackData::default() }
    }

    fn view(&self, role: Role, balance: f64, cost_basis: Option<f64>) -> AccountView<'_> {
        AccountView { id: &self.id, owner: &self.owner, kind: &self.kind, role, balance, cost_basis, pack: &self.pack }
    }
}

fn sum_of(parts: &retirecraft_core::IncomeParts) -> f64 {
    parts.parts.iter().map(|(_, _, a)| a).sum()
}

#[test]
fn there_is_one_kind_for_each_role_besides_the_pension_with_a_decision_and_every_kind_is_namespaced() {
    let pack = FlatPack::new();
    let decided = retirecraft_flat::kinds::DECIDED_PENSION;
    for role in [Role::PreTaxPension, Role::TaxFreeWrapper, Role::Taxable, Role::Cash, Role::HealthWrapper, Role::Other]
    {
        assert_eq!(pack.kinds().iter().filter(|k| k.role == role && k.id != decided).count(), 1, "{role:?}");
    }
    // The pension with a required decision (#421, #430) is a second pre-tax pension.
    assert!(pack.kinds().iter().any(|k| k.id == decided && k.role == Role::PreTaxPension));
    assert!(pack.kinds().iter().all(|k| k.id.starts_with("flat.")));
    assert!(pack.regions().is_empty());
}

#[test]
fn the_pack_has_no_limits_ages_or_milestones() {
    let pack = FlatPack::new();
    let rules = rules_at(&pack, 0.2);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let c = ctx(&state, &alive, 1.0);
    for spec in pack.kinds() {
        let owned = Owned::new("x", "a", &spec.id);
        let view = owned.view(spec.role, 1_000.0, Some(500.0));
        assert_eq!(rules.access(&c, &view), Access::Open);
        assert!(rules.required_withdrawals(&c, &[view]).is_empty());
    }
    let req = [ContributionRequest {
        account: "x".to_owned(),
        employee: 1e9,
        employer: 2e9,
        months: (YearMonth { year: 2026, month: 1 }, YearMonth { year: 2026, month: 12 }),
    }];
    let out = rules.contribute(&c, &income(&[]), &[], &req);
    let [result] = out.as_slice() else { panic!("one result for one request") };
    assert_eq!(result.refused, 0.0);
    assert_eq!(result.to_pot, 3e9);
    assert_eq!(result.cost_to_member, 1e9);
    assert!(pack.milestones(&plan(json!({}), &["a"]), &figures(&pack)).is_empty());
    assert!(rules.annuity_sources().is_empty());
}

#[test]
fn the_pack_maximum_is_the_owner_s_earnings_and_nothing_without_them() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let c = ctx(&state, &alive, 1.0);
    let owned = Owned::new("x", "a", "flat.pretax");
    let view = owned.view(Role::PreTaxPension, 0.0, None);
    let months = (YearMonth { year: 2026, month: 1 }, YearMonth { year: 2026, month: 12 });
    let mine = 40_000.0;
    let earned = income(&[("a", Character::Earnings, mine), ("b", Character::Earnings, 2.0 * mine)]);
    assert_eq!(rules.contribution_maximum(&c, &earned, &view, months), Some(mine), "the owner's, not anyone else's");
    assert_eq!(rules.contribution_maximum(&c, &income(&[]), &view, months), Some(0.0));
}

#[test]
fn a_withdrawal_is_characterised_in_full_by_the_role_it_comes_from() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let c = ctx(&state, &alive, 1.0);
    let owned = Owned::new("x", "a", "flat.x");
    let gross = 1_000.0;
    let roles = [
        (Role::PreTaxPension, true),
        (Role::TaxFreeWrapper, false),
        (Role::Cash, false),
        (Role::HealthWrapper, false),
        (Role::Other, false),
    ];
    for (role, taxable) in roles {
        let parts = rules.characterise(&c, &owned.view(role, 10_000.0, None), gross);
        assert_eq!(sum_of(&parts), gross, "{role:?}");
        assert!(parts.parts.iter().all(|(who, _, _)| who == "a"));
        let has_taxable = parts.parts.iter().any(|(_, ch, _)| *ch == Character::PensionTaxable);
        assert_eq!(has_taxable, taxable, "{role:?}");
    }
}

#[test]
fn a_taxable_withdrawal_is_gain_in_proportion_to_what_is_above_cost() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let c = ctx(&state, &alive, 1.0);
    let owned = Owned::new("x", "a", "flat.taxable");
    let gain_of = |basis: Option<f64>| -> f64 {
        let parts = rules.characterise(&c, &owned.view(Role::Taxable, 10_000.0, basis), 1_000.0);
        parts.parts.iter().filter(|(_, ch, _)| *ch == Character::RealisedGain).map(|(_, _, a)| a).sum()
    };
    assert!(gain_of(Some(2_000.0)) > gain_of(Some(8_000.0)));
    assert_eq!(gain_of(Some(10_000.0)), 0.0);
    assert_eq!(gain_of(Some(25_000.0)), 0.0);
    assert!(gain_of(None) >= gain_of(Some(0.0)));
    for basis in [None, Some(0.0), Some(4_000.0), Some(10_000.0)] {
        let parts = rules.characterise(&c, &owned.view(Role::Taxable, 10_000.0, basis), 1_000.0);
        assert_eq!(sum_of(&parts), 1_000.0);
    }
}

#[test]
fn growth_is_not_taxed_while_it_stays_in_an_account() {
    let rules = rules_at(&FlatPack::new(), 0.2);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let owned = Owned::new("x", "a", "flat.taxable");
    let parts = rules.characterise_growth(
        &ctx(&state, &alive, 1.0),
        &owned.view(Role::Taxable, 1_000.0, Some(0.0)),
        retirecraft_core::Growth { rate: 0.05, amount: 50.0 },
    );
    assert!(parts.parts.is_empty());
}

#[test]
fn a_conversion_is_taxed_exactly_as_the_same_amount_withdrawn_from_the_pension() {
    let rules = rules_at(&FlatPack::new(), 0.3);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let c = ctx(&state, &alive, 1.0);
    let pension = Owned::new("p", "a", "flat.pretax");
    let wrapper = Owned::new("w", "a", "flat.tax_free");
    let amount = 123_456.0;

    let [pair] = rules.conversions() else { panic!("exactly one pair") };
    assert_eq!((pair.from.as_str(), pair.to.as_str()), ("flat.pretax", "flat.tax_free"));

    let converted = rules
        .characterise_conversion(
            &c,
            &pension.view(Role::PreTaxPension, 1e6, None),
            &wrapper.view(Role::TaxFreeWrapper, 0.0, None),
            amount,
        )
        .expect("the pair is allowed");
    let withdrawn = rules.characterise(&c, &pension.view(Role::PreTaxPension, 1e6, None), amount);
    assert_eq!(converted.parts, withdrawn.parts);
    assert_eq!(sum_of(&converted), amount);
}

#[test]
fn every_other_pair_and_a_bad_amount_is_refused_with_a_coded_issue() {
    let rules = rules_at(&FlatPack::new(), 0.3);
    let state = rules.initial_state();
    let alive = people(&["a"]);
    let c = ctx(&state, &alive, 1.0);
    let pension = Owned::new("p", "a", "flat.pretax");
    let wrapper = Owned::new("w", "a", "flat.tax_free");
    let cash = Owned::new("c", "a", "flat.cash");
    let p = pension.view(Role::PreTaxPension, 1e6, None);
    let w = wrapper.view(Role::TaxFreeWrapper, 0.0, None);
    let k = cash.view(Role::Cash, 0.0, None);
    for (from, to) in [(&w, &p), (&p, &k), (&k, &w), (&p, &p)] {
        let refused = rules.characterise_conversion(&c, from, to, 10.0).expect_err("not an allowed pair");
        assert!(refused.code.starts_with("flat."));
    }
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(rules.characterise_conversion(&c, &p, &w, bad).is_err());
    }
    let when = YearMonth { year: 2026, month: 6 };
    let annuity = AnnuityEvent {
        from: p.id.to_owned(),
        when: StreamBoundary::Date(when),
        amount: AnnuityAmount::Fixed(10.0),
        tax_free_first: false,
        rate: 0.05,
        escalation: Escalation::Level,
        survivor: None,
        guarantee_years: None,
    };
    assert!(rules.annuity_purchase(&c, &p, &annuity, when, 10.0, false).is_err());
}

#[test]
fn a_main_home_is_untaxed_and_another_property_is_taxed_on_its_gain_by_share() {
    let rules = rules_at(&FlatPack::new(), 0.3);
    let state = rules.initial_state();
    let alive = people(&["a", "b"]);
    let c = ctx(&state, &alive, 1.0);
    let sale = |usage, basis| PropertySale {
        property: "p".to_owned(),
        usage,
        owners: vec![("a".to_owned(), 0.75), ("b".to_owned(), 0.25)],
        share: 1.0,
        proceeds: 500_000.0,
        costs: 10_000.0,
        cost_basis: basis,
        pack: PackData::default(),
    };
    assert!(rules.property_sale(&c, &sale(PropertyUse::MainHome, Some(100_000.0))).parts.is_empty());
    let parts = rules.property_sale(&c, &sale(PropertyUse::Other, Some(100_000.0)));
    let gain_of = |who: &str| -> f64 {
        parts.parts.iter().filter(|(p, ch, _)| p == who && *ch == Character::PropertyGain).map(|(_, _, a)| a).sum()
    };
    assert!(gain_of("a") > gain_of("b"));
    assert!((gain_of("a") + gain_of("b") - 390_000.0).abs() < 1e-6);
    let unknown = rules.property_sale(&c, &sale(PropertyUse::Other, None));
    assert!(unknown.parts.is_empty());
    assert!(!unknown.warnings.is_empty(), "an untaxed sale is never silent");

    // The sale hook sees the property's pack facts (#104): an exempt share lowers the gain.
    let exempt = PropertySale {
        pack: PackData(json!({ "gain_exempt_share": 0.5 })),
        ..sale(PropertyUse::Other, Some(100_000.0))
    };
    let lower: f64 = rules.property_sale(&c, &exempt).parts.iter().map(|(_, _, a)| a).sum();
    assert!(lower > 0.0 && lower < gain_of("a") + gain_of("b"), "{lower}");
}

#[test]
fn the_pack_offers_one_target_that_belongs_to_a_person() {
    let rules = rules_at(&FlatPack::new(), 0.3);
    let [target] = rules.targets() else { panic!("exactly one target") };
    assert_eq!(target.scope, TargetScope::Person);
    assert!(target.id.starts_with("flat."));
}

#[test]
fn a_fixed_amount_entitlement_pays_its_owner_from_the_age_claimed() {
    let pack = FlatPack::new();
    let streams_for = |claim: serde_json::Value| {
        let mut p = plan(json!({}), &["a"]);
        p.entitlements.push(entitlement("e", "a", json!({ "annual_amount": 12_000.0 }), claim));
        let rules = pack.prepare(&p, &figures(&pack), &PriceLevel::Constant(0.0)).expect("prepares");
        rules.entitlement_streams().streams
    };
    let now = streams_for(json!({}));
    let later = streams_for(json!({ "claim_age": 67 }));
    let [now] = now.as_slice() else { panic!("one stream") };
    let [later] = later.as_slice() else { panic!("one stream") };
    assert_eq!(now.annual_amount, 12_000.0);
    assert_eq!(now.owner.as_deref(), Some("a"));
    assert_ne!(now.start, later.start);
    assert_eq!(now.annual_amount, later.annual_amount);
}

#[test]
fn pack_state_is_shareable_and_effects_change_nothing() {
    fn is_shareable<T: Clone + Send + Sync>() {}
    is_shareable::<retirecraft_core::PackState>();
    is_shareable::<retirecraft_core::PackEffects>();
    let rules = rules_at(&FlatPack::new(), 0.3);
    let mut state = rules.initial_state();
    let before = format!("{state:?}");
    rules.apply(&mut state, &retirecraft_core::PackEffects::none());
    assert_eq!(before, format!("{state:?}"));
    assert!(rules.state_view(&state).is_empty());
}

/// The targets and conversion pairs the pack gives without a plan are the ones a prepared run's rules give (#106).
#[test]
fn the_targets_and_conversion_pairs_without_a_plan_are_the_prepared_rules_own() {
    let pack = FlatPack::new();
    let rules = rules_at(&pack, 0.3);
    let year = *figures(&pack).known.keys().next().unwrap_or_else(|| panic!("a known year"));
    assert_eq!(pack.targets(year), rules.targets());
    assert_eq!(pack.conversion_pairs(year), rules.conversions());
    assert!(!rules.targets().is_empty() && !rules.conversions().is_empty(), "the comparison is of something");
}
