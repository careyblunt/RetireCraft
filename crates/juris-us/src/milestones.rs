//! Dated ages the law sets for each person (docs/07 §5.9, §6.1; us.md §18), and the date rules the
//! hooks share with them, so a milestone and the hook it stands for can't disagree.
//!
//! A milestone that turns on "by the end of the year" is given at the birthday, with the year rule
//! in its label (us.md §18). No scheduled change of US law moves a milestone, so none carries a
//! later change.

use retirecraft_core::model::plan::Plan;
use retirecraft_core::{Citation, Date, Label, Milestone, YearMonth};

use crate::kinds::NEW_JERSEY;
use crate::sources;

/// The month access opens at 59½ (us.md §1.2, §9 Q5): the first month that begins on or after the
/// date six calendar months after the 59th birthday, so access never opens early. That date falls
/// on the 1st only for someone born on the 1st.
pub fn age_59_half(birth: Date) -> Option<YearMonth> {
    let six_months_on = birth.month_reaching_age(59)?.add_months(6);
    Some(if birth.day == 1 { six_months_on } else { six_months_on.add_months(1) })
}

/// The first month Social Security can be paid (us.md §12.3, §9 Q23): the month after the 62nd
/// birthday month, except for someone born on the 1st or 2nd, who starts in the birthday month.
pub fn social_security_earliest(birth: Date) -> Option<YearMonth> {
    let birthday = birth.month_reaching_age(62)?;
    Some(if birth.day <= 2 { birthday } else { birthday.add_months(1) })
}

/// Full retirement age in years and months (us.md §12.2, from 42 U.S.C. §416(l) [S56]). The row is
/// found by the year of the day before the birth date, since a person attains an age on the day
/// before the anniversary of their birth [S57 20 CFR 404.2(c)(4)]: someone born on 1 January is in
/// the row of the year before.
pub fn full_retirement_age(birth: Date) -> (u8, u8) {
    let year = if birth.month == 1 && birth.day == 1 { birth.year - 1 } else { birth.year };
    let step = |first: i32| u8::try_from((year - first + 1) * 2).unwrap_or(0);
    match year {
        ..=1937 => (65, 0),
        1938..=1942 => (65, step(1938)),
        1943..=1954 => (66, 0),
        1955..=1959 => (66, step(1955)),
        _ => (67, 0),
    }
}

/// The month a person reaches full retirement age (us.md §12.2): the month of the day before the
/// anniversary of birth that many years and months on [S57]. For someone born on the 1st that is
/// the month before the birthday month.
pub fn full_retirement_age_month(birth: Date) -> Option<YearMonth> {
    let (years, months) = full_retirement_age(birth);
    let month = birth.month_reaching_age(years)?.add_months(i64::from(months));
    Some(if birth.day == 1 { month.add_months(-1) } else { month })
}

/// The applicable age for required distributions (us.md §5.1, [S14 §401(a)(9)(C)(v); S22 (b)(2)]),
/// in years and months: 70½ for births before 1 July 1949, 72 to the end of 1950, 73 to the end of
/// 1959, and 75 from 1960. 1959 is unsettled in law; the pack uses 73 (§9 Q1) and warns.
pub fn rmd_applicable_age(birth: Date) -> (u8, u8) {
    match (birth.year, birth.month) {
        (..=1948, _) | (1949, ..=6) => (70, 6),
        (1949..=1950, _) => (72, 0),
        (1951..=1959, _) => (73, 0),
        _ => (75, 0),
    }
}

/// Whether the applicable age for this birth is unsettled in law: a 1959 birth (us.md §5.1, §9 Q1).
pub fn rmd_age_unsettled(birth: Date) -> bool {
    birth.year == 1959
}

/// The first distribution calendar year: the year the person attains the applicable age (us.md
/// §5.1 [S22 (b)(1)]).
pub fn rmd_first_year(birth: Date) -> Option<i32> {
    let (years, months) = rmd_applicable_age(birth);
    Some(birth.month_reaching_age(years)?.add_months(i64::from(months)).year)
}

fn milestone(who: &str, code: &str, when: Option<YearMonth>, label: &str, citation: Citation) -> Option<Milestone> {
    Some(Milestone {
        who: who.to_owned(),
        code: code.to_owned(),
        when: when?,
        label: Label::plain(label),
        citation,
        changes: Vec::new(),
    })
}

/// Every milestone for every person in `plan` (us.md §18). `us.age_60_survivor` is for a household
/// of two; `us.nj_age_62` for a household that lives in, or moves to, New Jersey.
pub fn milestones(plan: &Plan) -> Vec<Milestone> {
    let couple = plan.people.len() == 2;
    let in_new_jersey =
        plan.jurisdiction.region.as_deref() == Some(NEW_JERSEY) || plan.moves.iter().any(|m| m.region == NEW_JERSEY);
    let mut out = Vec::new();
    for p in &plan.people {
        let who = p.person.id.as_str();
        let birth = p.person.birth;
        let rmd_label = if rmd_age_unsettled(birth) {
            "Required minimum distributions start this year, at 73: the law is unsettled for people born in 1959"
        } else {
            "Required minimum distributions start this year"
        };
        let found = [
            milestone(
                who,
                "us.age_50",
                birth.month_reaching_age(50),
                "Age 50: catch-up contributions are allowed for the whole year",
                sources::both(sources::s40("§414(v)(5)"), sources::s42("§219(b)(5)(B)")),
            ),
            milestone(
                who,
                "us.age_55",
                birth.month_reaching_age(55),
                "Age 55: the Rule of 55 for workplace plans, and the HSA catch-up for the whole year",
                sources::both(sources::s12("§72(t)(2)(A)(v)"), sources::s44("§223(b)(3)")),
            ),
            milestone(
                who,
                "us.age_59_half",
                age_59_half(birth),
                "Age 59½: retirement accounts open without the 10% additional tax",
                sources::s12("§72(t)(2)(A)(i)"),
            ),
            milestone(
                who,
                "us.catch_up_60_63",
                birth.month_reaching_age(60),
                "Age 60: the higher catch-up, for the years you turn 60 to 63",
                sources::s40("§414(v)(2)(B)(i), (E)"),
            ),
            couple
                .then(|| {
                    milestone(
                        who,
                        "us.age_60_survivor",
                        birth.month_reaching_age(60),
                        "Age 60: the earliest age for a widow's or widower's benefit",
                        sources::s56("§416(l)(2)"),
                    )
                })
                .flatten(),
            milestone(
                who,
                "us.ss_earliest",
                social_security_earliest(birth),
                "The earliest month to claim Social Security",
                sources::both(sources::s56("§416(l)(2)"), sources::s57("§404.2(c)(4)")),
            ),
            milestone(
                who,
                "us.medicare_65",
                birth.month_reaching_age(65),
                "Age 65: Medicare",
                sources::both(sources::s59("§426(a)"), sources::s44("§223(b)(7)")),
            ),
            milestone(
                who,
                "us.full_retirement_age",
                full_retirement_age_month(birth),
                "Full retirement age for Social Security",
                sources::both(sources::s56("§416(l)"), sources::s57("§404.2(c)(4)")),
            ),
            milestone(
                who,
                "us.ss_age_70",
                birth.month_reaching_age(70),
                "Age 70: claiming Social Security later no longer raises it",
                sources::s54("§402(w)(2)(A)"),
            ),
            milestone(
                who,
                "us.rmd_start",
                rmd_first_year(birth).map(|year| YearMonth { year, month: 1 }),
                rmd_label,
                sources::both(sources::s14("§401(a)(9)(C)(v)"), sources::s22("(b)")),
            ),
            in_new_jersey
                .then(|| {
                    milestone(
                        who,
                        "us.nj_age_62",
                        birth.month_reaching_age(62),
                        "Age 62: New Jersey's retirement income exclusions, for the whole year",
                        sources::s121("p. 20, line 28a"),
                    )
                })
                .flatten(),
        ];
        out.extend(found.into_iter().flatten());
    }
    out
}
