//! The pack registry (docs/07 §11.3, #428): every built-in pack passes the core's schema checks, and a pack the core
//! refuses is kept by id with why, so a call that names it gives `pack_refused`, never `unknown_pack` (rule 15).

use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::schema::FieldType;
use retirecraft_core::validation::validate_pack_schemas;
use retirecraft_core::{
    EntitlementSpec, FieldSet, FieldSpec, FiguresSource, FiguresTimeline, FiscalYear, Issue, Jurisdiction, KindSpec,
    Milestone, RegionSpec, Rules,
};
use retirecraft_flat::FlatPack;
use retirecraft_ops::packs::{self, Registry};

#[test]
fn every_built_in_pack_passes_the_core_s_schema_checks_and_is_registered() {
    for pack in packs::built_in() {
        assert_eq!(validate_pack_schemas(pack.as_ref()), Vec::<Issue>::new(), "{}", pack.id());
        assert!(packs::find(pack.id()).is_ok(), "{} is registered", pack.id());
    }
    assert!(packs::refused().is_empty(), "the build refuses none of its own packs");
}

/// The flat pack, but with a person field both required and advanced, which the core refuses.
struct Faulty {
    inner: FlatPack,
    person: FieldSet,
}

impl Faulty {
    fn new() -> Self {
        let field = FieldSpec {
            name: "allowance",
            label_key: "Allowance",
            ty: FieldType::Bool,
            required: true,
            shown_when: None,
            help_key: None,
            unit_key: None,
            advanced: true,
            regions: &[],
        };
        Faulty { inner: FlatPack::new(), person: FieldSet { fields: vec![field] } }
    }
}

impl Jurisdiction for Faulty {
    fn id(&self) -> &'static str {
        self.inner.id()
    }
    fn regions(&self) -> &[RegionSpec] {
        self.inner.regions()
    }
    fn currency(&self) -> &'static str {
        self.inner.currency()
    }
    fn fiscal_year(&self) -> FiscalYear {
        self.inner.fiscal_year()
    }
    fn tax_year_label(&self, start_year: i32) -> String {
        self.inner.tax_year_label(start_year)
    }
    fn kinds(&self) -> &[KindSpec] {
        self.inner.kinds()
    }
    fn entitlement_kinds(&self) -> &[EntitlementSpec] {
        self.inner.entitlement_kinds()
    }
    fn person_fields(&self) -> &FieldSet {
        &self.person
    }
    fn dependant_fields(&self) -> &FieldSet {
        self.inner.dependant_fields()
    }
    fn milestones(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Milestone> {
        self.inner.milestones(plan, figs)
    }
    fn scenario_fields(&self) -> &FieldSet {
        self.inner.scenario_fields()
    }
    fn figures(&self) -> &dyn FiguresSource {
        self.inner.figures()
    }
    fn validate(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue> {
        self.inner.validate(plan, figs)
    }
    fn prepare(&self, plan: &Plan, figs: &FiguresTimeline, prices: &PriceLevel) -> Result<Box<dyn Rules>, Vec<Issue>> {
        self.inner.prepare(plan, figs, prices)
    }
}

#[test]
fn a_refused_pack_gives_pack_refused_with_the_core_s_problems_not_unknown_pack() {
    let faulty = Faulty::new();
    let id = faulty.id();
    let registry = Registry::new(vec![Box::new(faulty)]);
    let refused = registry.find(id).err().expect("the faulty pack is refused");
    assert_eq!(refused.code(), "pack_refused", "{refused}");
    let found: Vec<(&str, &str)> = refused.issues().iter().map(|i| (i.code.as_str(), i.path.as_str())).collect();
    assert_eq!(found, [("advanced_required", "person_fields.allowance")]);
    // It is listed as refused, not among the packs that can be used, and a pack the build lacks is still unknown.
    assert_eq!(registry.refused().iter().map(|r| r.id).collect::<Vec<_>>(), [id]);
    assert_eq!(registry.packs().count(), 0);
    assert_eq!(registry.find("no-such-pack").err().map(|e| e.code()), Some("unknown_pack"));
}
