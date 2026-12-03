//! The milestones (uk.md §18; docs/07 §6.1, Appendix C) and the age tests the hooks share with
//! them, so a milestone and the hook it stands for can't disagree. Each milestone is per person,
//! carries the day-level date in its label and a citation, and resolves to the month the date
//! falls in: the birthday month (uk.md §1 point 3, §9 Q11).

use retirecraft_core::model::plan::Plan;
use retirecraft_core::time::days_in_month;
use retirecraft_core::{Citation, Date, FiscalYear, Milestone, MilestoneChange, YearMonth};

use crate::book::Book;
use crate::figures::READ;
use crate::kinds::LIFETIME_ISA;

/// Normal minimum pension age (uk.md §3.1).
pub const MIN_PENSION_AGE: &str = "uk.min_pension_age";
/// State Pension age (uk.md §11.2).
pub const STATE_PENSION_AGE: &str = "uk.state_pension_age";
/// The 75th birthday (uk.md §6.1, §15.1).
pub const AGE_75: &str = "uk.age_75";
/// The 60th birthday, for a Lifetime ISA holder (uk.md §13.3, §9 Q31).
pub const LISA_AGE_60: &str = "uk.lisa_age_60";

/// The earliest birth the State Pension age table of uk.md §11.2 covers.
const EARLIEST_TABLED_BIRTH: Date = Date { year: 1954, month: 10, day: 6 };

/// The UK tax year: 6 April to 5 April (uk.md §1).
pub const FISCAL: FiscalYear = FiscalYear { start_month: 4 };

fn cite(document: &str, section: &str, url: &str) -> Citation {
    Citation { document: document.to_owned(), section: section.to_owned(), url: Some(url.to_owned()), read: READ }
}

fn iso(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// Whether someone born on `birth` has reached normal minimum pension age in `month`, by the age in
/// force in that month's tax year (uk.md §3.1; law starting on 6 April applies from 1 April, §1
/// point 2). An age is reached in the birthday month (§9 Q11).
pub fn pension_open(birth: Date, month: YearMonth, book: &Book) -> bool {
    let age = book.get(FISCAL.tax_year_of(month), "normal_minimum_pension_age").unwrap_or(f64::INFINITY);
    let whole = if age.is_finite() && age >= 0.0 { age.ceil().min(f64::from(u8::MAX)) as u8 } else { u8::MAX };
    birth.month_reaching_age(whole).is_some_and(|reached| month >= reached)
}

/// Whether a Lifetime ISA holder born on `birth` can withdraw without the charge in `month`: from
/// the 60th birthday (uk.md §13.3, [S94 para 4(1)]).
pub fn lisa_open(birth: Date, month: YearMonth) -> bool {
    birth.month_reaching_age(60).is_some_and(|reached| month >= reached)
}

/// A date `months` after `date`, on the same day, or the last day of that month where it has no
/// such day. For the 66-and-months band this gives exactly the three dates Pensions Act 1995 Sch.4
/// para 1(7A) sets for births on 31 July 1960, 31 December 1960 and 31 January 1961 (uk.md §11.2).
fn add_months_clamped(date: Date, months: i64) -> Option<Date> {
    let ym = date.year_month().add_months(months);
    let last = days_in_month(ym.year, ym.month)?;
    Some(Date { year: ym.year, month: ym.month, day: date.day.min(last) })
}

/// Table 4 of Pensions Act 1995 Sch.4 para 1(9): for births from 6 April 1977 to 5 April 1978,
/// band by band (each from the 6th of a month to the 5th of the next), the fixed date pensionable
/// age is reached (uk.md §11.2).
const TABLE_4: [(i32, u8); 12] = [
    (2044, 5),
    (2044, 7),
    (2044, 9),
    (2044, 11),
    (2045, 1),
    (2045, 3),
    (2045, 5),
    (2045, 7),
    (2045, 9),
    (2045, 11),
    (2046, 1),
    (2046, 3),
];

/// The band month of a birth for the tables that run from the 6th of one month to the 5th of the
/// next: the month the band starts in.
fn band_month(birth: Date) -> YearMonth {
    let ym = birth.year_month();
    if birth.day >= 6 { ym } else { ym.add_months(-1) }
}

/// State Pension age for someone born on `birth` (uk.md §11.2; Pensions Act 1995 Sch.4 para 1 as
/// amended by Pensions Act 2014 s.26). `None` for a birth before 6 October 1954, whose earlier
/// rules were not read: everyone born then reached it before 2020 (uk.md §11.2).
pub fn state_pension_age(birth: Date) -> Option<Date> {
    let d = |year, month, day| Date { year, month, day };
    if birth < EARLIEST_TABLED_BIRTH {
        None
    } else if birth < d(1960, 4, 6) {
        // Para 1(6): the 66th birthday.
        birth.anniversary(birth.year.checked_add(66)?)
    } else if birth < d(1961, 3, 6) {
        // Para 1(7), Table 3: 66 years and m months, m = 1 for 6 April – 5 May 1960, one more for
        // each later band, 11 for 6 February – 5 March 1961.
        let m = YearMonth { year: 1960, month: 4 }.months_until(band_month(birth)) + 1;
        add_months_clamped(birth, 66 * 12 + m)
    } else if birth < d(1977, 4, 6) {
        // Para 1(8): the 67th birthday.
        birth.anniversary(birth.year.checked_add(67)?)
    } else if birth < d(1978, 4, 6) {
        // Para 1(9), Table 4: a fixed date, the 6th of the month.
        let band = YearMonth { year: 1977, month: 4 }.months_until(band_month(birth));
        let (year, month) = *TABLE_4.get(usize::try_from(band).ok()?)?;
        Some(d(year, month, 6))
    } else {
        // Para 1(10): the 68th birthday.
        birth.anniversary(birth.year.checked_add(68)?)
    }
}

/// The normal minimum pension age milestones of one person: the first month access opens, and any
/// later change a scheduled change of law makes (uk.md §3.1 "Model at 1.0"). Scans the months from
/// the 50th to the 70th birthday, which holds every age the law has set.
fn min_pension_age(who: &str, birth: Date, book: &Book) -> Vec<Milestone> {
    let citation = cite(
        "Finance Act 2004 s.279(1) [S36]; HMRC Pensions Tax Manual PTM062100 [S37]",
        "uk.md §3.1, §18; s.279(1)(a)(ii)-(iii)",
        "https://www.legislation.gov.uk/ukpga/2004/12/section/279",
    );
    let (Some(from), Some(to)) = (birth.month_reaching_age(50), birth.month_reaching_age(70)) else {
        return Vec::new();
    };
    let mut transitions = Vec::new();
    let mut open = pension_open(birth, from, book);
    for i in 1..=from.months_until(to) {
        let month = from.add_months(i);
        let now = pension_open(birth, month, book);
        if now != open {
            transitions.push((month, now));
            open = now;
        }
    }
    let age_in = |month: YearMonth| book.get(FISCAL.tax_year_of(month), "normal_minimum_pension_age").unwrap_or(0.0);
    let birthday = |month: YearMonth| birth.anniversary(month.year).unwrap_or(birth);
    let base_age = book.get(i32::MIN, "normal_minimum_pension_age").unwrap_or(0.0);
    let Some(((first, _), later)) = transitions.split_first() else { return Vec::new() };
    let rises = age_in(*first) != base_age || !later.is_empty();
    let note = if rises { " (the minimum pension age rises on 6 April 2028, a change already in law)" } else { "" };
    let changes: Vec<MilestoneChange> = later
        .iter()
        .map(|(month, opens)| MilestoneChange {
            when: *month,
            label: if *opens {
                format!("Pension access opens again at {}, on {}", age_in(*month), iso(birthday(*month)))
            } else {
                format!(
                    "Pension access closes on {:04}-04-06: the minimum pension age rises to {}",
                    month.year,
                    age_in(*month)
                )
            },
        })
        .collect();
    let mut out = vec![Milestone {
        who: who.to_owned(),
        code: MIN_PENSION_AGE.to_owned(),
        when: *first,
        label: format!("Minimum pension age {}, reached on {}{note}", age_in(*first), iso(birthday(*first))),
        citation: citation.clone(),
        changes,
    }];
    // uk.md §3.1: where access closes again, a second milestone on the day it reopens.
    if let Some((month, true)) = later.last() {
        out.push(Milestone {
            who: who.to_owned(),
            code: MIN_PENSION_AGE.to_owned(),
            when: *month,
            label: format!("Minimum pension age {}, reached on {}{note}", age_in(*month), iso(birthday(*month))),
            citation,
            changes: Vec::new(),
        });
    }
    out
}

/// Every milestone of every person in `plan` (uk.md §18).
pub fn milestones(plan: &Plan, book: &Book) -> Vec<Milestone> {
    let mut out = Vec::new();
    for p in &plan.people {
        let who = &p.person.id;
        let birth = p.person.birth;
        out.extend(min_pension_age(who, birth, book));
        // Someone born before 6 October 1954 reached State Pension age before 2026 under rules
        // uk.md did not read (§11.2), so the milestone is the plan's start: a stream anchored to
        // it starts at once.
        let reached = match state_pension_age(birth) {
            Some(date) => Some((date.year_month(), format!("State Pension age, reached on {}", iso(date)))),
            None if birth < EARLIEST_TABLED_BIRTH => {
                Some((plan.start, "State Pension age, reached before the plan starts".to_owned()))
            }
            None => None,
        };
        if let Some((when, label)) = reached {
            out.push(Milestone {
                who: who.clone(),
                code: STATE_PENSION_AGE.to_owned(),
                when,
                label,
                citation: cite(
                    "Pensions Act 1995 Sch.4 [S74], as amended by Pensions Act 2014 s.26 [S75]",
                    "uk.md §11.2, §18; Sch.4 para 1(6)-(10)",
                    "https://www.legislation.gov.uk/ukpga/1995/26/schedule/4",
                ),
                changes: Vec::new(),
            });
        }
        if let Some(date) = birth.year.checked_add(75).and_then(|y| birth.anniversary(y)) {
            out.push(Milestone {
                who: who.clone(),
                code: AGE_75.to_owned(),
                when: date.year_month(),
                label: format!("75th birthday, on {}: pension tax relief ends and death benefits change", iso(date)),
                citation: cite(
                    "Finance Act 2004 s.188 [S115]",
                    "uk.md §6.1, §15.1, §18; s.188(3)(a)",
                    "https://www.legislation.gov.uk/ukpga/2004/12/section/188",
                ),
                changes: Vec::new(),
            });
        }
        let holds_lisa = plan.accounts.iter().any(|a| a.account.owner == *who && a.account.kind == LIFETIME_ISA);
        if holds_lisa && let Some(date) = birth.year.checked_add(60).and_then(|y| birth.anniversary(y)) {
            out.push(Milestone {
                who: who.clone(),
                code: LISA_AGE_60.to_owned(),
                when: date.year_month(),
                label: format!("60th birthday, on {}: Lifetime ISA withdrawals free of the charge", iso(date)),
                citation: cite(
                    "Individual Savings Account Regulations 1998 (SI 1998/1870), Schedule [S94]",
                    "uk.md §13.3, §18, §9 Q31; para 4(1)",
                    "https://www.legislation.gov.uk/uksi/1998/1870/schedule",
                ),
                changes: Vec::new(),
            });
        }
    }
    out
}
