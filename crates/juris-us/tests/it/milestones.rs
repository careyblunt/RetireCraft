//! Milestones against dates of birth (us.md §18). The expected ages and years are the law as
//! us.md states it, each with its section; the rest are relations.

use retirecraft_core::{Date, FiguresTimeline, Jurisdiction, Milestone, Rules, YearMonth};
use retirecraft_juris_us::UsPack;
use retirecraft_juris_us::milestones::{age_59_half, full_retirement_age_month};
use retirecraft_juris_us::rules::RMD_AGE_1959_UNSETTLED;

use crate::support::{Who, figures, household, joint, person, plan, rules, single};

fn milestones_of(people: &[Who], region: &str) -> Vec<Milestone> {
    let filing = if people.len() == 2 { joint() } else { single() };
    let plan = plan(&household(people, Some(region), Vec::new(), filing));
    let figs: FiguresTimeline = figures();
    UsPack::new().milestones(&plan, &figs)
}

fn when(found: &[Milestone], who: &str, code: &str) -> Option<YearMonth> {
    found.iter().find(|m| m.who == who && m.code == code).map(|m| m.when)
}

fn months(from: YearMonth, to: YearMonth) -> i64 {
    from.months_until(to)
}

/// Every day of a leap year and of the year after, as dates of birth.
fn every_birthday() -> impl Iterator<Item = Date> {
    (1960..=1961).flat_map(|year| {
        (1..=12u8).flat_map(move |month| (1..=31u8).filter_map(move |day| Date::new(year, month, day).ok()))
    })
}

#[test]
fn access_at_59_and_a_half_opens_six_months_after_the_birthday_month_only_for_a_birthday_on_the_1st() {
    // us.md §1.2, §9 Q5: the first month that begins on or after the date six calendar months after
    // the 59th birthday, so access never opens before the person is 59½.
    for birth in every_birthday() {
        let birthday = birth.month_reaching_age(59).unwrap();
        let opens = age_59_half(birth).unwrap();
        let expected = if birth.day == 1 { 6 } else { 7 };
        assert_eq!(months(birthday, opens), expected, "born {birth:?}");
    }
}

#[test]
fn milestones_come_in_the_order_of_the_ages_they_stand_for() {
    let order = [
        "us.age_50",
        "us.age_55",
        "us.age_59_half",
        "us.catch_up_60_63",
        "us.ss_earliest",
        "us.medicare_65",
        "us.full_retirement_age",
        "us.ss_age_70",
        "us.rmd_start",
    ];
    for birth in every_birthday().step_by(17) {
        let found = milestones_of(&[person("ann", (birth.year, birth.month, birth.day))], "ca");
        let dates: Vec<YearMonth> = order.iter().map(|code| when(&found, "ann", code).unwrap()).collect();
        assert!(dates.windows(2).all(|w| w[0] < w[1]), "born {birth:?}: {dates:?}");
        // Each carries a citation and a label (R18, R14).
        assert!(found.iter().all(|m| !m.citation.document.is_empty() && !m.label.key.is_empty()));
    }
}

#[test]
fn required_distributions_start_in_the_year_of_the_applicable_age_for_the_birth() {
    // us.md §5.1 [S14 §401(a)(9)(C)(v); S22 (b)(2)]: 70½ before 1 July 1949, 72 to 1950, 73 to
    // 1959 (1959 decided as 73, §9 Q1), 75 from 1960.
    let cases = [
        ((1949, 6, 30), 1949 + 70), // 70½ reached on 30 December 2019
        ((1949, 7, 1), 1949 + 72),
        ((1950, 12, 31), 1950 + 72),
        ((1951, 1, 1), 1951 + 73),
        ((1958, 12, 31), 1958 + 73),
        ((1959, 6, 15), 1959 + 73),
        ((1960, 1, 1), 1960 + 75),
    ];
    for (birth, year) in cases {
        let found = milestones_of(&[person("ann", birth)], "ca");
        assert_eq!(when(&found, "ann", "us.rmd_start"), Some(YearMonth { year, month: 1 }), "born {birth:?}");
    }
}

#[test]
fn a_1959_birth_says_its_rmd_age_is_unsettled_and_no_other_year_does() {
    // us.md §5.1, §9 Q1: the warning on any 1959 birth, and the label says so.
    for (year, unsettled) in [(1958, false), (1959, true), (1960, false)] {
        let people = [person("ann", (year, 5, 5))];
        let found = milestones_of(&people, "ca");
        let label = &found.iter().find(|m| m.code == "us.rmd_start").unwrap().label;
        assert_eq!(label.key.contains("1959"), unsettled, "{label:?}");
        let plan = plan(&household(&people, Some("ca"), Vec::new(), single()));
        let warned = rules(&plan)
            .entitlement_streams()
            .warnings
            .iter()
            .any(|w| w.code == RMD_AGE_1959_UNSETTLED && w.person.as_deref() == Some("ann"));
        assert_eq!(warned, unsettled, "born {year}");
    }
}

#[test]
fn someone_born_on_1_january_reaches_full_retirement_age_with_the_year_before() {
    // us.md §12.2 [S56 §416(l); S57 20 CFR 404.2(c)(4)]: born 1 January 1960 is in the 1959 row,
    // 66 and 10 months, reached on 31 October 2026; born 2 January 1960 is 67, reached in January
    // 2027.
    let first = full_retirement_age_month(Date { year: 1960, month: 1, day: 1 }).unwrap();
    let second = full_retirement_age_month(Date { year: 1960, month: 1, day: 2 }).unwrap();
    assert_eq!(first, YearMonth { year: 2026, month: 10 });
    assert_eq!(second, YearMonth { year: 2027, month: 1 });
}

#[test]
fn social_security_can_start_in_the_birthday_month_only_for_a_birthday_on_the_1st_or_2nd() {
    // us.md §12.3, §9 Q23.
    for day in 1..=28u8 {
        let found = milestones_of(&[person("ann", (1964, 4, day))], "ca");
        let birthday = YearMonth { year: 1964 + 62, month: 4 };
        let expected = if day <= 2 { 0 } else { 1 };
        assert_eq!(months(birthday, when(&found, "ann", "us.ss_earliest").unwrap()), expected, "day {day}");
    }
}

#[test]
fn the_survivor_and_new_jersey_milestones_appear_only_where_they_apply() {
    let couple = [person("ann", (1964, 4, 9)), person("ben", (1966, 8, 3))];
    let alone = [person("ann", (1964, 4, 9))];
    let has = |found: &[Milestone], code: &str| found.iter().any(|m| m.code == code);

    // us.md §18, §9 Q34: the widow(er)'s earliest age is for a household of two.
    assert!(has(&milestones_of(&couple, "ca"), "us.age_60_survivor"));
    assert!(!has(&milestones_of(&alone, "ca"), "us.age_60_survivor"));
    // us.md §17.13, §9 Q51(c): New Jersey's age 62, on 31 December, for a New Jersey household.
    let nj = milestones_of(&alone, "nj");
    assert!(!has(&milestones_of(&alone, "ca"), "us.nj_age_62"));
    assert_eq!(when(&nj, "ann", "us.nj_age_62"), Some(YearMonth { year: 1964 + 62, month: 4 }));
}
