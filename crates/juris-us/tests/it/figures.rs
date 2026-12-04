//! The figures (docs/07 §6.4, §8.2): a user's changes round-trip through the core's timeline, and
//! later years are indexed, held or changed by law as us.md says.

use retirecraft_core::model::price_level::{PriceCurve, PriceLevel};
use retirecraft_core::{FigureIndexing, FiguresTimeline, FiscalYear, Jurisdiction, Rules, figures_timeline};
use retirecraft_juris_us::figures::{
    BRACKETS_JOINT, BRACKETS_SINGLE, FIGURES, Indexing, Kind, NIIT_THRESHOLD_JOINT, REVISION_2026, SENIOR_DEDUCTION,
    STANDARD_DEDUCTION_JOINT, STANDARD_DEDUCTION_SINGLE, spec,
};
use retirecraft_juris_us::{UsPack, YearFigures};

fn timeline(text: &str) -> Result<(FiguresTimeline, Vec<retirecraft_core::Warning>), Vec<retirecraft_core::Issue>> {
    let pack = UsPack::new();
    let overrides = pack.figures().parse_overrides(text)?;
    figures_timeline(pack.figures(), &overrides)
}

fn year(figs: &FiguresTimeline, tax_year: i32, inflation: f64) -> YearFigures {
    let curve = PriceCurve::new(&PriceLevel::Constant(inflation), FiscalYear { start_month: 1 });
    YearFigures::for_year(figs, tax_year, &curve).unwrap()
}

fn built_in() -> YearFigures {
    let figs = UsPack::new().figures().built_in(2026).unwrap();
    YearFigures::parse(&figs.data, "figures").unwrap()
}

#[test]
fn every_figure_the_pack_names_is_in_the_built_in_year_with_its_sources_and_revision() {
    let figs = UsPack::new().figures().built_in(2026).unwrap();
    assert!(YearFigures::parse(&figs.data, "figures").is_ok());
    assert!(!figs.sources.is_empty() && figs.sources.iter().all(|s| s.url.is_some()), "R4, R18");
    // us.md §9 Q4: 2027 is not built in until the Verifier has read its tables.
    assert!(UsPack::new().figures().built_in(2027).is_none());
}

#[test]
fn a_change_round_trips_and_a_change_to_the_built_in_value_is_no_edit() {
    let own = built_in().get(STANDARD_DEDUCTION_SINGLE);
    // The built-in value written as a whole number is the same figure: nothing is edited.
    let same = format!(
        r#"{{ "years": {{ "2026": {{ "revisions": {{ "{STANDARD_DEDUCTION_SINGLE}": {REVISION_2026} }},
            "{STANDARD_DEDUCTION_SINGLE}": {} }} }} }}"#,
        own as i64
    );
    let (figs, warnings) = timeline(&same).unwrap();
    assert!(!figs.edited && warnings.is_empty());

    let raised = own + 500.0;
    let text = format!(
        r#"{{ "years": {{ "2026": {{ "revisions": {{ "{STANDARD_DEDUCTION_SINGLE}": {REVISION_2026} }},
            "{STANDARD_DEDUCTION_SINGLE}": {raised} }} }} }}"#
    );
    let (figs, warnings) = timeline(&text).unwrap();
    assert!(figs.edited && warnings.is_empty());
    let applied = year(&figs, 2026, 0.025);
    assert_eq!(applied.get(STANDARD_DEDUCTION_SINGLE), raised);
    // Nothing else moved.
    assert_eq!(applied.get(STANDARD_DEDUCTION_JOINT), built_in().get(STANDARD_DEDUCTION_JOINT));
    assert_eq!(applied.brackets(BRACKETS_JOINT), built_in().brackets(BRACKETS_JOINT));
}

#[test]
fn a_change_made_against_an_older_revision_keeps_the_user_s_value_and_warns_with_both() {
    let own = built_in().get(NIIT_THRESHOLD_JOINT);
    let text = format!(
        r#"{{ "years": {{ "2026": {{ "revisions": {{ "{NIIT_THRESHOLD_JOINT}": {} }}, "{NIIT_THRESHOLD_JOINT}": {} }} }} }}"#,
        REVISION_2026 + 1,
        own + 1.0
    );
    let (figs, warnings) = timeline(&text).unwrap();
    assert_eq!(year(&figs, 2026, 0.0).get(NIIT_THRESHOLD_JOINT), own + 1.0);
    let w = warnings.iter().find(|w| w.code == "us.figures_revised").expect("a warning");
    assert_eq!(w.data["built_in"].as_f64(), Some(own));
    assert_eq!(w.data["yours"].as_f64(), Some(own + 1.0));
}

#[test]
fn only_a_figure_changed_against_an_older_revision_is_warned_about() {
    // Two figures of one year, one changed against an older revision and one against the current (#118).
    let text = format!(
        r#"{{ "years": {{ "2026": {{
            "revisions": {{ "{NIIT_THRESHOLD_JOINT}": {}, "{STANDARD_DEDUCTION_SINGLE}": {REVISION_2026} }},
            "{NIIT_THRESHOLD_JOINT}": {}, "{STANDARD_DEDUCTION_SINGLE}": {} }} }} }}"#,
        REVISION_2026.checked_sub(1).expect("the built-in year has a revision before it"),
        built_in().get(NIIT_THRESHOLD_JOINT) + 1.0,
        built_in().get(STANDARD_DEDUCTION_SINGLE) + 1.0
    );
    let (_, warnings) = timeline(&text).unwrap();
    let named: Vec<&str> =
        warnings.iter().filter(|w| w.code == "us.figures_revised").filter_map(|w| w.data["figure"].as_str()).collect();
    assert_eq!(named, [NIIT_THRESHOLD_JOINT], "{warnings:?}");
}

#[test]
fn a_rate_schedule_can_be_changed_whole_but_not_out_of_order() {
    let text = r#"{ "years": { "2026": { "revisions": { "brackets_single": 1 }, "brackets_single": [
        { "over": 0, "rate": 0.1 }, { "over": 20000, "rate": 0.2 } ] } } }"#;
    let (figs, _) = timeline(text).unwrap();
    assert_eq!(year(&figs, 2026, 0.0).brackets(BRACKETS_SINGLE), &[(0.0, 0.1), (20_000.0, 0.2)]);

    let falling = r#"{ "years": { "2026": { "revisions": { "brackets_single": 1 }, "brackets_single": [
        { "over": 0, "rate": 0.1 }, { "over": 20000, "rate": 0.2 }, { "over": 10000, "rate": 0.3 } ] } } }"#;
    let issues = timeline(falling).unwrap_err();
    assert!(issues.iter().any(|i| i.code == "us.bad_schedule" && i.path.ends_with("brackets_single")), "{issues:?}");
}

#[test]
fn an_unknown_figure_or_a_year_with_no_built_in_figures_is_refused_with_its_path() {
    let issues = timeline(
        r#"{ "years": { "2026": { "revisions": { "standard_deduction_singel": 1 }, "standard_deduction_singel": 1 } } }"#,
    )
    .unwrap_err();
    assert!(issues.iter().any(|i| i.path == "years.2026.standard_deduction_singel"), "{issues:?}");
    let issues = timeline(
        r#"{ "years": { "2027": { "revisions": { "standard_deduction_single": 1 }, "standard_deduction_single": 1 } } }"#,
    )
    .unwrap_err();
    assert!(issues.iter().any(|i| i.path.starts_with("years.2027")), "{issues:?}");
    let issues = timeline(r#"{ "years": { "2026": { "standard_deduction_single": -5 } } }"#).unwrap_err();
    assert!(issues.iter().any(|i| i.path == "years.2026.revisions"), "{issues:?}");
    assert!(issues.iter().any(|i| i.path == "years.2026.standard_deduction_single"), "{issues:?}");
}

#[test]
fn later_years_index_by_prices_to_each_figure_s_step_and_hold_what_the_statute_fixes() {
    let (figs, _) = timeline(r#"{ "years": {} }"#).unwrap();
    let known = year(&figs, 2026, 0.03);
    let later = year(&figs, 2028, 0.03);
    for spec in FIGURES {
        match (spec.kind, spec.indexing) {
            (Kind::Amount, Indexing::Step(step)) => {
                let v = later.get(spec.name);
                assert!(v > known.get(spec.name), "{} rose", spec.name);
                assert_eq!(v % step, 0.0, "{} is a multiple of {step}", spec.name);
            }
            (Kind::Amount, Indexing::Unrounded) => {
                assert!(later.get(spec.name) > known.get(spec.name), "{}", spec.name)
            }
            // us.md §3.4, §3.5 [S7 §63(c)(2)(A); S5 §1(j)(5)(B)(i)]: set from another figure.
            (Kind::Amount, Indexing::Scaled { of, by }) => {
                assert_eq!(later.get(spec.name), later.get(of) * by, "{} follows {of}", spec.name);
                assert!(later.get(spec.name) > known.get(spec.name), "{} rose", spec.name);
            }
            (Kind::Brackets, Indexing::Step(step)) => {
                let (k, l) = (known.brackets(spec.name), later.brackets(spec.name));
                assert_eq!(k.len(), l.len());
                for ((ko, kr), (lo, lr)) in k.iter().zip(l) {
                    assert_eq!(kr, lr, "{}: rates never index", spec.name);
                    assert!(*lo >= *ko && lo % step == 0.0, "{}: {ko} to {lo}", spec.name);
                }
            }
            // Rates and fixed figures hold (us.md §3.6, §3.7, §11.6).
            _ => assert_eq!(later.get(spec.name), known.get(spec.name), "{}", spec.name),
        }
    }
    // With no inflation an indexed year is the known one.
    assert_eq!(year(&figs, 2030, 0.0).get(STANDARD_DEDUCTION_JOINT), known.get(STANDARD_DEDUCTION_JOINT));
}

#[test]
fn the_seniors_deduction_ends_from_2029_by_law_and_not_before() {
    // us.md §3.6, §19 [S8 §151(d)(5)(C)(i)]: taxable years beginning before 1 January 2029.
    let (figs, _) = timeline(r#"{ "years": {} }"#).unwrap();
    assert!(year(&figs, 2028, 0.03).get(SENIOR_DEDUCTION) > 0.0);
    assert_eq!(year(&figs, 2029, 0.03).get(SENIOR_DEDUCTION), 0.0);
    assert_eq!(year(&figs, 2040, 0.03).get(SENIOR_DEDUCTION), 0.0);
    assert!(figs.scheduled.iter().all(|c| c.figure.starts_with("us.") && !c.source.document.is_empty()));
}

#[test]
fn a_plan_s_rules_hold_figures_for_every_year_it_runs() {
    use crate::support::{household, person, plan, rules, single};
    let plan = plan(&household(&[person("ann", (1960, 3, 10))], Some("ca"), Vec::new(), single()));
    let rules = rules(&plan);
    assert!((2026..=1960 + 90).all(|y| rules.figures_for(y).is_some()));
}

#[test]
fn california_s_unpublished_2026_phase_out_start_is_indexed_from_the_published_2025_one() {
    use retirecraft_core::LaterYears;
    use retirecraft_juris_us::state_figures::{CA_PHASEOUT_PUBLISHED_SINGLE, CA_PHASEOUT_SINGLE};
    let (figs, _) = timeline(r#"{ "years": {} }"#).unwrap();
    // us.md §17.4, §9 Q29: the figures hold the 2025 start as published; 2026's own is not published.
    let published = built_in().get(CA_PHASEOUT_PUBLISHED_SINGLE);
    assert_eq!(built_in().get(CA_PHASEOUT_SINGLE), 0.0);
    // The run's 2026 start is the 2025 one indexed one year, and a later year goes on from there.
    let (y26, y27) = (year(&figs, 2026, 0.025), year(&figs, 2027, 0.025));
    assert!(y26.get(CA_PHASEOUT_SINGLE) > published);
    assert!(y27.get(CA_PHASEOUT_SINGLE) > y26.get(CA_PHASEOUT_SINGLE));
    assert!((y27.get(CA_PHASEOUT_SINGLE) - published * 1.025_f64.powi(2)).abs() < 1e-6);
    // With later years held, nothing is indexed.
    let held = FiguresTimeline { later_years: LaterYears::Held, ..figs.clone() };
    assert_eq!(year(&held, 2026, 0.025).get(CA_PHASEOUT_SINGLE), published);
    assert_eq!(year(&held, 2028, 0.025).get(CA_PHASEOUT_SINGLE), published);
}

#[test]
fn a_phase_out_start_the_user_enters_for_2026_is_used_as_it_is_even_at_the_published_value() {
    use retirecraft_juris_us::state_figures::{CA_PHASEOUT_PUBLISHED_SINGLE, CA_PHASEOUT_SINGLE};
    let published = built_in().get(CA_PHASEOUT_PUBLISHED_SINGLE);
    for entered in [published, 300_000.0] {
        let text = format!(
            r#"{{ "years": {{ "2026": {{ "revisions": {{ "{CA_PHASEOUT_SINGLE}": {REVISION_2026} }},
                "{CA_PHASEOUT_SINGLE}": {entered} }} }} }}"#
        );
        let (figs, _) = timeline(&text).unwrap();
        assert_eq!(year(&figs, 2026, 0.025).get(CA_PHASEOUT_SINGLE), entered);
    }
}

#[test]
fn the_run_says_when_it_uses_a_phase_out_start_derived_from_the_published_one() {
    use retirecraft_core::model::price_level::PriceLevel;
    use retirecraft_juris_us::rules::FIGURE_DERIVED;
    use retirecraft_juris_us::state_figures::CA_PHASEOUT_SINGLE;

    use crate::support::{household, person, plan, single};
    let h = household(&[person("ann", (1980, 6, 15))], Some("ca"), Vec::new(), single());
    let warnings_for = |text: &str, region: Option<&str>| {
        let (figs, _) = timeline(text).unwrap();
        let mut h = h.clone();
        h.jurisdiction.region = region.map(str::to_owned);
        let rules = UsPack::new().rules(&plan(&h), &figs, &PriceLevel::Constant(0.025)).unwrap();
        rules.entitlement_streams().warnings.into_iter().filter(|w| w.code == FIGURE_DERIVED).collect::<Vec<_>>()
    };
    // us.md §17.4: the figures show 0 for 2026, and the run says which value it used instead.
    let said = warnings_for(r#"{ "years": {} }"#, Some("ca"));
    let single = said.iter().find(|w| w.data["figure"] == CA_PHASEOUT_SINGLE);
    let (published, used) = single
        .map_or((0.0, 0.0), |w| (w.data["published"].as_f64().unwrap_or(0.0), w.data["used"].as_f64().unwrap_or(0.0)));
    assert!(published > 0.0 && used > published, "{said:?}");
    assert!(single.is_some_and(|w| w.data["published_year"] == 2025 && w.data["held"] == false));
    assert_eq!(said.len(), 2, "one for each figure, once");
    // A start the user enters for 2026 is not derived, so nothing is said; and a plan outside
    // California has no use for it.
    let entered = format!(
        r#"{{ "years": {{ "2026": {{ "revisions": {{ "{CA_PHASEOUT_SINGLE}": {REVISION_2026}, "ca_credit_phaseout_joint": {REVISION_2026} }},
            "{CA_PHASEOUT_SINGLE}": 300000, "ca_credit_phaseout_joint": 600000 }} }} }}"#
    );
    assert!(warnings_for(&entered, Some("ca")).is_empty());
    assert!(warnings_for(r#"{ "years": {} }"#, Some("tx")).is_empty());
}

/// A figure's value as the thresholds it holds: the amount, or a schedule's `over` of each row.
fn thresholds(figures: &YearFigures, name: &str) -> Vec<f64> {
    match spec(name).map(|s| s.kind) {
        Some(Kind::Brackets) => figures.brackets(name).iter().map(|(over, _)| *over).collect(),
        _ => vec![figures.get(name)],
    }
}

/// Every figure of every built-in year has its info, and the next year moves it as the info says
/// (#117): an indexed figure rises with prices (a threshold of 0 stays 0), a held one stays, and a
/// scaled one is the figure it follows times its factor. A figure a scheduled change sets in the
/// next year is law, not indexing, so it is left out. Every figure is editable.
#[test]
fn each_figure_s_info_says_how_the_next_year_moves_it() {
    let pack = UsPack::new();
    let source = pack.figures();
    let (figs, _) = timeline(r#"{ "years": {} }"#).unwrap();
    for known_year in source.built_in_years() {
        let next_year = known_year + 1;
        let (known, next) = (year(&figs, *known_year, 0.10), year(&figs, next_year, 0.10));
        let by_law: Vec<&str> = source
            .scheduled()
            .iter()
            .filter(|c| c.from_tax_year == next_year)
            .map(|c| c.figure.trim_start_matches("us."))
            .collect();
        let built = source.built_in(*known_year).unwrap();
        for id in built.data.0.as_object().unwrap().keys() {
            let Some(info) = source.figure_info(id) else { panic!("{id} has no info") };
            assert!(info.editable, "{id}");
            if by_law.contains(&id.as_str()) {
                continue;
            }
            let (before, after) = (thresholds(&known, id), thresholds(&next, id));
            match &info.indexing {
                FigureIndexing::Indexed { .. } => {
                    assert_eq!(before.len(), after.len(), "{id}");
                    for (b, a) in before.iter().zip(&after) {
                        assert!(if *b > 0.0 { a > b } else { a == b }, "{id}: {b} to {a}");
                    }
                }
                FigureIndexing::Held => assert_eq!(after, before, "{id}"),
                FigureIndexing::Scaled { of, factor } => {
                    let followed = next.get(of) * factor;
                    assert!((next.get(id) - followed).abs() < 1e-6, "{id} follows {of}");
                    assert!(next.get(of) > known.get(of), "{of}, which {id} follows, moved");
                }
                other => panic!("{id}: the US pack has no {other:?} figure"),
            }
        }
    }
}
