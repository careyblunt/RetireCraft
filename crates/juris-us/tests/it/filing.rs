//! Filing status (us.md §2): joint for the year of death, single from the next tax year (§2.3,
//! §9 Q6), and checked against the household.

use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::returns::{FixedReturns, deterministic_rates};
use retirecraft_core::sim::projection::Projection;
use retirecraft_core::sim::{prepare_run, simulate};
use retirecraft_core::{Jurisdiction, Rules};
use retirecraft_juris_us::{FilingStatus, UsPack};
use serde_json::json;

use crate::support::{Who, ctx, figures, household, joint, person, plan, rules, single};

/// A couple where Ann dies at 80, in 2040, and Ben lives on.
fn couple() -> [Who; 2] {
    [
        Who { life_expectancy: 80, ..person("ann", (1960, 3, 10)) },
        Who { life_expectancy: 95, ..person("ben", (1962, 7, 20)) },
    ]
}

fn project(scenario_pack: serde_json::Value) -> Projection {
    let household = household(&couple(), Some("ca"), Vec::new(), scenario_pack);
    let plan = plan(&household);
    let pack = UsPack::new();
    let run = prepare_run(&plan, &pack, &figures(), &PriceLevel::Constant(0.025)).unwrap();
    let a = plan.resolve_assumptions(retirecraft_core::model::assumptions::RunKind::Projection).unwrap();
    simulate(&run, &FixedReturns::new(deterministic_rates(&a.returns, &a.volatility, a.deterministic_rate)), 0)
}

/// Whether a period's tax was worked out on one joint return: one line for the household.
fn files_jointly(lines: &[retirecraft_core::TaxLine]) -> bool {
    !lines.is_empty() && lines.iter().all(|l| l.person.is_none())
}

#[test]
fn a_couple_files_jointly_through_the_year_of_death_and_the_survivor_single_from_the_next() {
    let death_year = 1960 + 80;
    let projection = project(joint());
    for p in &projection.periods {
        assert_eq!(files_jointly(&p.tax_lines), p.tax_year <= death_year, "tax year {}", p.tax_year);
    }
    assert!(projection.periods.iter().any(|p| p.tax_year > death_year), "the plan runs past the death");
    // The state view says from when, and says it only after the death.
    let single_from = |p: &retirecraft_core::sim::projection::PeriodSnapshot| {
        p.pack_state.iter().find(|l| l.label_key == "Files single from the tax year").map(|l| l.value)
    };
    for p in &projection.periods {
        let shown = single_from(p);
        if p.tax_year <= death_year {
            assert_eq!(shown, None, "tax year {}", p.tax_year);
        } else {
            assert_eq!(shown, Some(f64::from(death_year + 1)), "tax year {}", p.tax_year);
        }
    }
}

#[test]
fn two_unmarried_people_each_file_single_before_and_after_a_death() {
    let projection = project(single());
    assert!(projection.periods.iter().all(|p| p.tax_lines.iter().all(|l| l.person.is_some())));
    assert!(
        projection.periods.iter().all(|p| p.pack_state.iter().all(|l| l.label_key != "Files single from the tax year"))
    );
}

#[test]
fn on_death_changes_the_status_only_from_the_next_tax_year() {
    let household = household(&couple(), Some("ca"), Vec::new(), joint());
    let plan = plan(&household);
    let rules = rules(&plan);
    let both = ["ann".to_owned(), "ben".to_owned()];
    let mut state = rules.initial_state();
    let changes = rules.on_death(&ctx(2040, &both, &state), &"ann".to_owned(), &[]);
    rules.apply(&mut state, &changes.effects);
    let survivor = ["ben".to_owned()];
    assert_eq!(rules.filing_status(&ctx(2040, &both, &state)), FilingStatus::MarriedFilingJointly);
    assert_eq!(rules.filing_status(&ctx(2041, &survivor, &state)), FilingStatus::Single);
    assert_eq!(rules.filing_status(&ctx(2060, &survivor, &state)), FilingStatus::Single);
}

#[test]
fn joint_filing_needs_two_people_and_a_status_must_be_chosen() {
    let pack = UsPack::new();
    let alone = household(&[person("ann", (1960, 3, 10))], Some("ca"), Vec::new(), joint());
    let issues = pack.validate(&plan(&alone), &figures());
    assert!(issues.iter().any(|i| i.code == "us.joint_needs_two" && i.path == "pack.filing_status"), "{issues:?}");

    let unstated = household(&couple(), Some("ca"), Vec::new(), json!({}));
    let issues = pack.validate(&plan(&unstated), &figures());
    assert!(issues.iter().any(|i| i.code == "us.missing_field" && i.path == "pack.filing_status"), "{issues:?}");

    let fine = household(&couple(), Some("ca"), Vec::new(), joint());
    assert_eq!(pack.validate(&plan(&fine), &figures()), Vec::new());
}
