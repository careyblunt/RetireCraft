//! The sources the pack cites, from the source list in `docs/rules/us.md` §0 (R4, R18). Each is
//! named by its id there, so a reader can go from a citation in the code to the row that lists it.

use retirecraft_core::{Citation, Date};

/// When part 1's sources (S1–S33) were read (us.md §0).
const PART_1_READ: Date = Date { year: 2026, month: 12, day: 2 };

/// When part 2's sources (S34–S88) were read: 2 or 3 December 2026 (us.md §0); the later date is
/// given, since the source list doesn't say which.
const PART_2_READ: Date = Date { year: 2026, month: 12, day: 3 };

fn cite(document: &str, section: &str, url: &str, read: Date) -> Citation {
    Citation { document: document.to_owned(), section: section.to_owned(), url: Some(url.to_owned()), read }
}

/// S1: Rev. Proc. 2025-32, the 2026 inflation-adjusted items.
pub fn s1(section: &str) -> Citation {
    cite("Rev. Proc. 2025-32 (S1)", section, "https://www.irs.gov/pub/irs-drop/rp-25-32.pdf", PART_1_READ)
}

/// S5: 26 U.S.C. §1.
pub fn s5(section: &str) -> Citation {
    cite("26 U.S.C. §1 (S5)", section, "https://www.law.cornell.edu/uscode/text/26/1", PART_1_READ)
}

/// S7: 26 U.S.C. §63.
pub fn s7(section: &str) -> Citation {
    cite("26 U.S.C. §63 (S7)", section, "https://www.law.cornell.edu/uscode/text/26/63", PART_1_READ)
}

/// S8: 26 U.S.C. §151(d)(5)(C), the deduction for seniors.
pub fn s8(section: &str) -> Citation {
    cite("26 U.S.C. §151 (S8)", section, "https://www.law.cornell.edu/uscode/text/26/151", PART_1_READ)
}

/// S11: 26 U.S.C. §1411, the net investment income tax.
pub fn s11(section: &str) -> Citation {
    cite("26 U.S.C. §1411 (S11)", section, "https://www.law.cornell.edu/uscode/text/26/1411", PART_1_READ)
}

/// S12: 26 U.S.C. §72(t), the additional tax on early distributions.
pub fn s12(section: &str) -> Citation {
    cite("26 U.S.C. §72 (S12)", section, "https://www.law.cornell.edu/uscode/text/26/72", PART_1_READ)
}

/// S14: 26 U.S.C. §401(a)(9), required distributions.
pub fn s14(section: &str) -> Citation {
    cite("26 U.S.C. §401 (S14)", section, "https://www.law.cornell.edu/uscode/text/26/401", PART_1_READ)
}

/// S22: 26 CFR 1.401(a)(9)-2, the applicable age.
pub fn s22(section: &str) -> Citation {
    cite(
        "26 CFR 1.401(a)(9)-2 (S22)",
        section,
        "https://www.ecfr.gov/current/title-26/section-1.401(a)(9)-2",
        PART_1_READ,
    )
}

/// S34: Notice 2025-67, the 2026 retirement plan and IRA amounts.
pub fn s34(section: &str) -> Citation {
    cite("Notice 2025-67 (S34)", section, "https://www.irs.gov/pub/irs-drop/n-25-67.pdf", PART_2_READ)
}

/// S36: Rev. Proc. 2025-19, the 2026 HSA and HDHP amounts.
pub fn s36(section: &str) -> Citation {
    cite("Rev. Proc. 2025-19 (S36)", section, "https://www.irs.gov/pub/irs-drop/rp-25-19.pdf", PART_2_READ)
}

/// S40: 26 U.S.C. §414(v), catch-up contributions.
pub fn s40(section: &str) -> Citation {
    cite("26 U.S.C. §414 (S40)", section, "https://www.law.cornell.edu/uscode/text/26/414", PART_2_READ)
}

/// S44: 26 U.S.C. §223(b), HSA limits.
pub fn s44(section: &str) -> Citation {
    cite("26 U.S.C. §223 (S44)", section, "https://www.law.cornell.edu/uscode/text/26/223", PART_2_READ)
}

/// S56: 42 U.S.C. §416(l), retirement age.
pub fn s56(section: &str) -> Citation {
    cite("42 U.S.C. §416 (S56)", section, "https://www.law.cornell.edu/uscode/text/42/416", PART_2_READ)
}

/// S54: 42 U.S.C. §402, old-age and survivor benefits.
pub fn s54(section: &str) -> Citation {
    cite("42 U.S.C. §402 (S54)", section, "https://www.law.cornell.edu/uscode/text/42/402", PART_2_READ)
}

/// S59: 42 U.S.C. §426(a), Medicare entitlement.
pub fn s59(section: &str) -> Citation {
    cite("42 U.S.C. §426 (S59)", section, "https://www.law.cornell.edu/uscode/text/42/426", PART_2_READ)
}

/// S121: the New Jersey Division of Taxation's 2025 NJ-1040 instructions, read 2026-12-03 (#73).
pub fn s121(section: &str) -> Citation {
    cite(
        "New Jersey Division of Taxation, 2025 NJ-1040 instructions (S121)",
        section,
        "https://www.nj.gov/treasury/taxation/pdf/current/1040i.pdf",
        PART_2_READ,
    )
}
