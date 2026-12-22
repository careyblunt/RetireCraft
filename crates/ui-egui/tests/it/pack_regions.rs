//! A pack field the household is out of region for is not asked, and what is stored for it is kept (#626): the person
//! form, the Overview's plan choices and the Plans screen's pack decisions, for an Illinois and an Ohio household.

use crate::QUICK_PATHS;
use crate::accounts::Got;
use retirecraft_ops::{Session, sample};
use retirecraft_store::Store;
use retirecraft_ui::i18n::set_lang;
use retirecraft_ui::screens::household::HouseholdModel;
use retirecraft_ui::screens::net_worth_view::NetWorthScreen;
use retirecraft_ui::screens::scenarios::ScenariosModel;
use retirecraft_ui::shell::{Intent, ShellModel, Source};

const RATE: &str = "state_income_tax_rate";
const BAILEY: &str = "nc_bailey_vested";

/// The Illinois sample, living in `region`, opened in a shell over a data folder.
fn shell_in(region: &str) -> Got<(tempfile::TempDir, ShellModel)> {
    set_lang(craft::i18n::Lang::EN);
    let dir = tempfile::tempdir()?;
    let mut household = sample::household_of(sample::US_ILLINOIS_COUPLE)?;
    household.jurisdiction.region = Some(region.to_owned());
    // A value stored for a field out of region stays in the household.
    if let Some(map) = household.scenarios.first_mut().and_then(|s| s.pack.0.as_object_mut()) {
        map.insert(RATE.to_owned(), serde_json::json!(0.03));
    }
    Store::new(dir.path()).save(&household, None)?;
    let root = dir.path().to_path_buf();
    let mut model = ShellModel::new(move || Session::new(Store::new(root.clone())));
    model.apply(Intent::Open(Source::Stored(household.id.clone())));
    if model.household() != Some(household.id.as_str()) {
        return Err("the household did not open".into());
    }
    Ok((dir, model))
}

fn overview_fields(shell: &mut ShellModel) -> Got<Vec<String>> {
    if let Some(screen) = shell.projection() {
        screen.set_paths(QUICK_PATHS);
    }
    let mut screen = NetWorthScreen::default();
    screen.refresh(shell);
    let output = shell.projection().and_then(|s| s.output().cloned()).ok_or("a result")?;
    Ok(output.scenario_fields.into_iter().map(|f| f.name).collect())
}

fn plan_decisions(shell: &ShellModel) -> Vec<String> {
    let mut model = ScenariosModel::default();
    model.refresh(shell);
    model.decisions().map(|(fields, _)| fields.fields.into_iter().map(|f| f.name).collect()).unwrap_or_default()
}

fn person_questions(shell: &ShellModel) -> Vec<String> {
    let mut model = HouseholdModel::default();
    model.refresh(shell);
    model.person_fields().fields.iter().map(|f| f.name.clone()).collect()
}

#[test]
fn the_state_rate_is_asked_in_ohio_and_not_in_illinois_and_what_was_stored_stays() -> Got<()> {
    let (_il_dir, mut il) = shell_in("il")?;
    let (_oh_dir, mut oh) = shell_in("oh")?;
    assert!(!overview_fields(&mut il)?.iter().any(|n| n == RATE), "Overview, Illinois");
    assert!(overview_fields(&mut oh)?.iter().any(|n| n == RATE), "Overview, Ohio");
    assert!(!plan_decisions(&il).iter().any(|n| n == RATE), "Plans, Illinois");
    assert!(plan_decisions(&oh).iter().any(|n| n == RATE), "Plans, Ohio");
    // Hiding is not deleting.
    let held = retirecraft_ui::screens::common::read_household(&il).map_err(|e| e.to_string())?.household;
    assert_eq!(held.scenarios.first().map(|s| s.pack[RATE].clone()).unwrap_or_default(), serde_json::json!(0.03));
    Ok(())
}

#[test]
fn an_illinois_person_is_not_asked_the_north_carolina_question_and_a_north_carolina_one_is() -> Got<()> {
    let (_il_dir, il) = shell_in("il")?;
    let (_nc_dir, nc) = shell_in("nc")?;
    assert!(!person_questions(&il).iter().any(|n| n == BAILEY));
    assert!(person_questions(&nc).iter().any(|n| n == BAILEY));
    Ok(())
}
