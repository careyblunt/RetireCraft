//! Milestones against the date of birth (uk.md §18), and the pack test of docs/07 §6.1: a
//! milestone's month is the first period in which the hook it stands for changes its answer. The
//! dates expected come from the statute's own cases as uk.md cites them (R21).

use retirecraft_core::model::account::Role;
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::{Access, AccountView, Date, Jurisdiction, LabelArg, Milestone, PackData, PeriodCtx, YearMonth};
use retirecraft_juris_uk::UkPack;
use retirecraft_juris_uk::milestones::state_pension_age;
use serde_json::json;

use crate::fixture::{account, date, figures, person, plan, workplace_pension};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn milestones_of(births: &[(&str, Date)], lisa_for: &[&str]) -> Vec<Milestone> {
    let pack = UkPack::new();
    let mut p = plan(Some("eng"), births.iter().map(|(id, b)| person(id, *b)).collect());
    for who in lisa_for {
        p.accounts.push(account(
            &format!("lisa-{who}"),
            who,
            "uk.lifetime_isa",
            Role::TaxFreeWrapper,
            json!({}),
            json!({}),
        ));
    }
    pack.milestones(&p, &figures(&pack))
}

fn find<'a>(all: &'a [Milestone], who: &str, code: &str) -> Vec<&'a Milestone> {
    all.iter().filter(|m| m.who == who && m.code == code).collect()
}

#[test]
fn the_minimum_pension_age_is_55_or_57_by_the_date_of_the_birthday_and_closes_again_in_april_2028() {
    // uk.md §3.1 "Model at 1.0": the three cases.
    let early = date(1960, 6, 15);
    let caught = date(1972, 6, 10);
    let late = date(1975, 1, 20);
    let all = milestones_of(&[("early", early), ("caught", caught), ("late", late)], &[]);

    let m = find(&all, "early", "uk.min_pension_age");
    assert_eq!(m.len(), 1);
    assert_eq!(Some(m[0].when), early.month_reaching_age(55));
    assert!(m[0].changes.is_empty());

    let m = find(&all, "caught", "uk.min_pension_age");
    assert_eq!(Some(m[0].when), caught.month_reaching_age(55));
    let changes: Vec<YearMonth> = m[0].changes.iter().map(|c| c.when).collect();
    assert_eq!(changes, vec![ym(2028, 4), caught.month_reaching_age(57).unwrap()]);
    let text = m[0].label.english();
    assert!(text.contains("2028"), "the label names the scheduled change: {text}");
    // A second milestone on the 57th birthday (uk.md §3.1).
    assert_eq!(m.get(1).map(|m| m.when), caught.month_reaching_age(57));

    let m = find(&all, "late", "uk.min_pension_age");
    assert_eq!(m.len(), 1);
    assert_eq!(Some(m[0].when), late.month_reaching_age(57));
}

#[test]
fn state_pension_age_follows_the_statute_s_table_and_its_fixed_dates() {
    // uk.md §11.2, Pensions Act 1995 Sch.4 para 1(6)-(10) and (7A).
    let cases = [
        (date(1958, 3, 1), date(2024, 3, 1)),    // the 66th birthday
        (date(1960, 7, 31), date(2026, 11, 30)), // para 1(7A)
        (date(1960, 12, 31), date(2027, 9, 30)), // para 1(7A)
        (date(1961, 1, 31), date(2027, 11, 30)), // para 1(7A)
        (date(1965, 5, 5), date(2032, 5, 5)),    // the 67th birthday
        (date(1977, 4, 10), date(2044, 5, 6)),   // Table 4, first band
        (date(1978, 4, 5), date(2046, 3, 6)),    // Table 4, last band
        (date(1980, 1, 1), date(2048, 1, 1)),    // the 68th birthday
    ];
    for (birth, expected) in cases {
        assert_eq!(state_pension_age(birth), Some(expected), "born {birth:?}");
    }
    assert_eq!(state_pension_age(date(1950, 1, 1)), None, "the earlier rules were not read");
}

#[test]
fn a_later_birth_never_reaches_state_pension_age_earlier_and_it_lies_between_66_and_68() {
    let mut day = date(1954, 10, 6);
    let mut previous: Option<Date> = None;
    while day < date(1980, 1, 1) {
        let spa = state_pension_age(day).unwrap();
        assert!(previous.is_none_or(|p| spa >= p), "born {day:?}: {spa:?} before {previous:?}");
        assert!(spa.year_month() >= day.month_reaching_age(66).unwrap(), "born {day:?}");
        assert!(spa.year_month() <= day.month_reaching_age(68).unwrap(), "born {day:?}");
        previous = Some(spa);
        let last = retirecraft_core::time::days_in_month(day.year, day.month).unwrap();
        day = if day.day < last {
            Date { day: day.day + 1, ..day }
        } else if day.month < 12 {
            date(day.year, day.month + 1, 1)
        } else {
            date(day.year + 1, 1, 1)
        };
    }
}

#[test]
fn milestones_carry_the_day_level_date_and_a_citation() {
    let birth = date(1965, 5, 5);
    let all = milestones_of(&[("a", birth)], &["a"]);
    let spa = find(&all, "a", "uk.state_pension_age")[0];
    assert!(spa.label.english().contains("2032-05-05"), "{:?}", spa.label);
    // The date is an argument, for the interface to format, and never inside the key (#102).
    assert_eq!(spa.label.args.get("date"), Some(&LabelArg::Date(date(2032, 5, 5))));
    for m in &all {
        for label in std::iter::once(&m.label).chain(m.changes.iter().map(|c| &c.label)) {
            let year_in_key = label.key.as_bytes().windows(4).any(|w| w.iter().all(u8::is_ascii_digit));
            assert!(!year_in_key, "a date in the key: {label:?}");
            assert!(
                label.args.keys().all(|name| label.key.contains(&format!("{{{name}}}"))),
                "every argument has its placeholder: {label:?}"
            );
        }
    }
    assert!(all.iter().all(|m| !m.citation.document.is_empty() && m.citation.url.is_some()));
    assert_eq!(Some(find(&all, "a", "uk.age_75")[0].when), birth.month_reaching_age(75));
    assert_eq!(Some(find(&all, "a", "uk.lisa_age_60")[0].when), birth.month_reaching_age(60));
}

#[test]
fn only_a_lifetime_isa_holder_has_the_age_60_milestone() {
    let all = milestones_of(&[("holder", date(1990, 2, 1)), ("other", date(1990, 2, 1))], &["holder"]);
    assert_eq!(find(&all, "holder", "uk.lisa_age_60").len(), 1);
    assert!(find(&all, "other", "uk.lisa_age_60").is_empty());
}

/// Whether `kind` owned by `who` is open in each tax year from `from` to `to`.
fn access_by_year(
    births: &[(&str, Date)],
    who: &str,
    kind: &str,
    years: std::ops::RangeInclusive<i32>,
) -> Vec<(i32, Access)> {
    let pack = UkPack::new();
    let mut p = plan(Some("eng"), births.iter().map(|(id, b)| person(id, *b)).collect());
    p.accounts.push(workplace_pension("dc", who));
    let rules = match pack.prepare(&p, &figures(&pack), &PriceLevel::Constant(0.02)) {
        Ok(rules) => rules,
        Err(issues) => {
            assert!(issues.is_empty(), "a valid plan is refused: {issues:?}");
            return Vec::new();
        }
    };
    let state = rules.initial_state();
    let alive: Vec<String> = births.iter().map(|(id, _)| (*id).to_owned()).collect();
    let (id, owner, kind) = ("dc".to_owned(), who.to_owned(), kind.to_owned());
    let pack_data = PackData(json!({}));
    let view = AccountView {
        id: &id,
        owner: &owner,
        kind: &kind,
        role: Role::PreTaxPension,
        balance: 1.0,
        cost_basis: None,
        pack: &pack_data,
    };
    years
        .map(|year| {
            let ctx = PeriodCtx {
                period: 0,
                tax_year: year,
                start: ym(year, 4),
                end: ym(year + 1, 4),
                fraction: 1.0,
                region: Some("eng"),
                alive: &alive,
                state: &state,
            };
            (year, rules.access(&ctx, &view))
        })
        .collect()
}

/// The tax year of the first period that starts on or after `day`: the period from which a
/// day-level milestone changes access (uk.md §1, whole-period access).
fn first_period_from(day: Date) -> i32 {
    if day <= date(day.year, 4, 6) { day.year } else { day.year + 1 }
}

#[test]
fn pension_access_changes_at_the_first_period_starting_on_or_after_each_milestone() {
    let births = [
        date(1960, 6, 15),
        date(1972, 6, 10),
        date(1972, 2, 10),
        date(1971, 8, 1),
        date(1975, 1, 20),
        date(1973, 4, 3),
    ];
    for birth in births {
        let all = milestones_of(&[("a", birth)], &[]);
        let first = find(&all, "a", "uk.min_pension_age")[0];
        let opening = |when: YearMonth| birth.anniversary(when.year).unwrap();
        // The first milestone opens access; its changes close it on 6 April of the rise, then
        // reopen it on a birthday.
        let mut expected: Vec<i32> = vec![first_period_from(opening(first.when))];
        for (i, c) in first.changes.iter().enumerate() {
            let day = if i % 2 == 0 { date(c.when.year, 4, 6) } else { opening(c.when) };
            expected.push(first_period_from(day));
        }
        let years = access_by_year(&[("a", birth)], "a", "uk.dc_workplace", 2010..=2040);
        let changed: Vec<i32> = years.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0).collect();
        // An opening and a closure that fall in the same period cancel; the milestone notes both.
        let mut noted = expected.clone();
        noted.dedup();
        let cancelled: Vec<i32> =
            noted.iter().copied().filter(|y| expected.iter().filter(|e| *e == y).count() % 2 == 0).collect();
        noted.retain(|y| !cancelled.contains(y));
        assert_eq!(changed, noted, "born {birth:?}: {years:?}");
        assert_eq!(years.first().map(|y| y.1), Some(Access::Closed), "closed before any milestone");
    }
}

#[test]
fn someone_55_on_1_to_5_april_2028_waits_for_57() {
    // uk.md §1 point 2: the age of 57 applies from the 2028/29 tax year, which starts on 6 April.
    let birth = date(1973, 4, 3);
    let m =
        find(&milestones_of(&[("a", birth)], &[]), "a", "uk.min_pension_age").into_iter().cloned().collect::<Vec<_>>();
    assert_eq!(m.len(), 1);
    assert_eq!(Some(m[0].when), birth.month_reaching_age(57));
}

#[test]
fn a_lifetime_isa_is_charged_until_the_first_period_after_60() {
    let birth = date(1970, 9, 1);
    let years = access_by_year(&[("a", birth)], "a", "uk.lifetime_isa", 2025..=2032);
    let turn = first_period_from(birth.anniversary(2030).unwrap());
    for (year, access) in years {
        if year < turn {
            assert!(matches!(access, Access::Penalised { rate } if rate > 0.0), "{year}: {access:?}");
        } else {
            assert_eq!(access, Access::Open, "{year}");
        }
    }
}

#[test]
fn someone_born_before_the_table_has_reached_state_pension_age_at_the_plan_s_start() {
    // uk.md §11.2: everyone born before 6 October 1954 reached it before 2020.
    let all = milestones_of(&[("a", date(1950, 3, 1)), ("b", date(1954, 10, 5))], &[]);
    for who in ["a", "b"] {
        let spa = find(&all, who, "uk.state_pension_age");
        assert_eq!(spa.len(), 1, "{who}");
        assert_eq!(spa[0].when, crate::fixture::START, "{who}");
    }
    // 55 before 6 April 2010, when the age was 50: no minimum pension age milestone.
    assert!(find(&all, "a", "uk.min_pension_age").is_empty());
}
