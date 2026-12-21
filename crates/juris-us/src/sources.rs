//! The sources the pack cites, from the source list in `docs/rules/us.md` §0 (R4, R18). Each is
//! named by its id there, so a reader can go from a citation in the code to the row that lists it.

use retirecraft_core::{Citation, Date};

/// When part 1's sources (S1–S33) were read (us.md §0).
const PART_1_READ: Date = Date { year: 2026, month: 12, day: 2 };

/// When part 2's sources (S34–S88) were read. us.md §0 says "on 2026-12-02 or 2026-12-03" and
/// gives no date for each source, so the later date is used: no citation claims a reading before
/// it happened.
const PART_2_READ: Date = Date { year: 2026, month: 12, day: 3 };

/// When the state research (#73) read S89–S140: 2026-12-03 (us.md §0).
const STATE_RESEARCH_READ: Date = Date { year: 2026, month: 12, day: 3 };

/// `document` without the source's id in parentheses at its end, such as " (S56)": the id is how this crate and
/// us.md name a source, not a name a user knows, so it never reaches a citation's text (#597).
fn named(document: &str) -> &str {
    let Some((name, tail)) = document.rsplit_once(" (S") else { return document };
    match tail.strip_suffix(')') {
        Some(digits) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => document,
    }
}

fn cite(document: &str, section: &str, url: &str, read: Date) -> Citation {
    Citation { document: named(document).to_owned(), section: section.to_owned(), url: Some(url.to_owned()), read }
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

/// S42: 26 U.S.C. §219, the IRA deduction.
pub fn s42(section: &str) -> Citation {
    cite("26 U.S.C. §219 (S42)", section, "https://www.law.cornell.edu/uscode/text/26/219", PART_2_READ)
}

/// S44: 26 U.S.C. §223(b), HSA limits.
pub fn s44(section: &str) -> Citation {
    cite("26 U.S.C. §223 (S44)", section, "https://www.law.cornell.edu/uscode/text/26/223", PART_2_READ)
}

/// S47: 26 U.S.C. §86, taxation of Social Security benefits.
pub fn s47(section: &str) -> Citation {
    cite("26 U.S.C. §86 (S47)", section, "https://www.law.cornell.edu/uscode/text/26/86", PART_2_READ)
}

/// S48: 26 U.S.C. §121, the exclusion of gain on selling a main home.
pub fn s48(section: &str) -> Citation {
    cite("26 U.S.C. §121 (S48)", section, "https://www.law.cornell.edu/uscode/text/26/121", PART_2_READ)
}

/// S49: 26 U.S.C. §1211(b), the limit on capital losses.
pub fn s49(section: &str) -> Citation {
    cite("26 U.S.C. §1211 (S49)", section, "https://www.law.cornell.edu/uscode/text/26/1211", PART_2_READ)
}

/// S56: 42 U.S.C. §416(l), retirement age.
pub fn s56(section: &str) -> Citation {
    cite("42 U.S.C. §416 (S56)", section, "https://www.law.cornell.edu/uscode/text/42/416", PART_2_READ)
}

/// S54: 42 U.S.C. §402, old-age and survivor benefits.
pub fn s54(section: &str) -> Citation {
    cite("42 U.S.C. §402 (S54)", section, "https://www.law.cornell.edu/uscode/text/42/402", PART_2_READ)
}

/// S57: 20 CFR 404.2(c)(4), attainment of age.
pub fn s57(section: &str) -> Citation {
    cite("20 CFR 404.2 (S57)", section, "https://www.ecfr.gov/current/title-20/section-404.2", PART_2_READ)
}

/// S59: 42 U.S.C. §426(a), Medicare entitlement.
pub fn s59(section: &str) -> Citation {
    cite("42 U.S.C. §426 (S59)", section, "https://www.law.cornell.edu/uscode/text/42/426", PART_2_READ)
}

/// S65: California FTB, the 2026 California tax rate schedules.
pub fn s65(section: &str) -> Citation {
    cite(
        "California FTB, 2026 California Tax Rate Schedules (S65)",
        section,
        "https://www.ftb.ca.gov/forms/2026/2026-540-tax-rate-schedules.pdf",
        PART_2_READ,
    )
}

/// S66: California FTB, Tax News October 2026, "2026 Indexing".
pub fn s66(section: &str) -> Citation {
    cite(
        "California FTB, Tax News October 2026 (S66)",
        section,
        "https://www.ftb.ca.gov/about-ftb/newsroom/tax-news/2026/10.html",
        PART_2_READ,
    )
}

/// S67: California FTB, the 2025 Form 540 booklet.
pub fn s67(section: &str) -> Citation {
    cite(
        "California FTB, 2025 Form 540 booklet (S67)",
        section,
        "https://www.ftb.ca.gov/forms/2025/2025-540-booklet.pdf",
        PART_2_READ,
    )
}

/// S68: New York Tax Law section 601, the rate tables and the supplemental tax.
pub fn s68(section: &str) -> Citation {
    cite(
        "New York Tax Law §601 (S68)",
        section,
        "https://legislation.nysenate.gov/pdf/laws/TAX601",
        STATE_RESEARCH_READ,
    )
}

/// S69: New York Tax Law section 612, New York adjusted gross income.
pub fn s69(section: &str) -> Citation {
    cite(
        "New York Tax Law §612 (S69)",
        section,
        "https://legislation.nysenate.gov/pdf/laws/TAX612",
        STATE_RESEARCH_READ,
    )
}

/// S70: New York IT-201-I (2025), the instructions for Form IT-201.
pub fn s70(section: &str) -> Citation {
    cite(
        "New York IT-201-I, 2025 instructions (S70)",
        section,
        "https://www.tax.ny.gov/pdf/current_forms/it/it201i.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S80: Revised Code of Washington chapter 82.87, the capital gains excise tax.
pub fn s80(section: &str) -> Citation {
    cite("RCW 82.87 (S80)", section, "https://app.leg.wa.gov/RCW/default.aspx?cite=82.87.040", PART_2_READ)
}

/// S81: Washington DOR, "Do you owe capital gains tax?".
pub fn s81(section: &str) -> Citation {
    cite(
        "Washington DOR, Do you owe capital gains tax? (S81)",
        section,
        "https://dor.wa.gov/taxes-rates/other-taxes/capital-gains-tax/do-you-owe-capital-gains-tax",
        PART_2_READ,
    )
}

/// S89: New York Laws of 2025 chapter 59, Part B.
pub fn s89(section: &str) -> Citation {
    cite(
        "New York Laws of 2025 ch. 59 (S89)",
        section,
        "https://legislation.nysenate.gov/pdf/bills/2025/S3009C",
        STATE_RESEARCH_READ,
    )
}

/// S90: New York Tax Law section 614, the standard deduction.
pub fn s90(section: &str) -> Citation {
    cite(
        "New York Tax Law §614 (S90)",
        section,
        "https://legislation.nysenate.gov/pdf/laws/TAX614",
        STATE_RESEARCH_READ,
    )
}

/// S72: the Pennsylvania Tax Reform Code of 1971 (Act 2), §§301, 302.
pub fn s72(section: &str) -> Citation {
    cite(
        "Pennsylvania Tax Reform Code of 1971, Act 2 (S72)",
        section,
        "https://www.palegis.us/statutes/unconsolidated/law-information/view-statute?txtType=PDF&SessYr=1971&ActNum=0002.&SessInd=0",
        PART_2_READ,
    )
}

/// S74: the Pennsylvania DOR's PA Personal Income Tax Guide.
pub fn s74(section: &str) -> Citation {
    cite(
        "Pennsylvania DOR, PA Personal Income Tax Guide (S74)",
        section,
        "https://www.pa.gov/en/agencies/revenue/forms-and-publications/pa-personal-income-tax-guide/gross-compensation.html",
        PART_2_READ,
    )
}

/// S75: the Illinois 2025 IL-1040 instructions, read again by the state research (#73).
pub fn s75(section: &str) -> Citation {
    cite(
        "Illinois 2025 IL-1040 instructions (S75)",
        section,
        "https://tax.illinois.gov/content/dam/soi/en/web/tax/forms/incometax/documents/currentyear/individual/il-1040-instr.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S76: Illinois Booklet IL-700-T, effective 1 January 2026.
pub fn s76(section: &str) -> Citation {
    cite(
        "Illinois Booklet IL-700-T, 2026 (S76)",
        section,
        "https://tax.illinois.gov/content/dam/soi/en/web/tax/forms/withholding/documents/currentyear/il-700-t.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S77: Illinois Publication 120, Retirement Income.
pub fn s77(section: &str) -> Citation {
    cite(
        "Illinois Publication 120 (S77)",
        section,
        "https://tax.illinois.gov/content/dam/soi/en/web/tax/research/publications/pubs/documents/pub-120.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S95: the Illinois DOR's answer 851 on the personal exemption.
pub fn s95(section: &str) -> Citation {
    cite(
        "Illinois DOR, answer 851 (S95)",
        section,
        "https://tax.illinois.gov/questionsandanswers/answer.851.html",
        STATE_RESEARCH_READ,
    )
}

/// S99: the Georgia DOR's 2025 IT-511 booklet.
pub fn s99(section: &str) -> Citation {
    cite(
        "Georgia DOR, 2025 IT-511 booklet (S99)",
        section,
        "https://dor.georgia.gov/document/document/2025-it-511-individual-income-tax-booklet/download",
        STATE_RESEARCH_READ,
    )
}

/// S101: Georgia HB 463 (2026), Act 465.
pub fn s101(section: &str) -> Citation {
    cite(
        "Georgia HB 463 (2026), Act 465 (S101)",
        section,
        "https://www.legis.ga.gov/api/legislation/document/20252026/249080",
        STATE_RESEARCH_READ,
    )
}

/// S105: Georgia HB 1437 (2022), the $5,000 of earned income.
pub fn s105(section: &str) -> Citation {
    cite(
        "Georgia HB 1437 (2022) (S105)",
        section,
        "https://gov.georgia.gov/document/2022-signed-legislation/hb-1437/download",
        STATE_RESEARCH_READ,
    )
}

/// S113: the North Carolina DOR's D-401 2025 instructions.
pub fn s113(section: &str) -> Citation {
    cite(
        "North Carolina DOR, D-401 2025 instructions (S113)",
        section,
        "https://www.ncdor.gov/2025-d-401-individual-income-tax-instructions/open",
        STATE_RESEARCH_READ,
    )
}

/// S114: the North Carolina DOR's "Tax Rate Schedules".
pub fn s114(section: &str) -> Citation {
    cite(
        "North Carolina DOR, Tax Rate Schedules (S114)",
        section,
        "https://www.ncdor.gov/taxes-forms/tax-rate-schedules",
        STATE_RESEARCH_READ,
    )
}

/// S121: the New Jersey Division of Taxation's 2025 NJ-1040 instructions, read 2026-12-03 (#73).
pub fn s121(section: &str) -> Citation {
    cite(
        "New Jersey Division of Taxation, 2025 NJ-1040 instructions (S121)",
        section,
        "https://www.nj.gov/treasury/taxation/pdf/current/1040i.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S123: the New Jersey Tax Rate Schedules, "2020 and After".
pub fn s123(section: &str) -> Citation {
    cite(
        "New Jersey Tax Rate Schedules, 2020 and After (S123)",
        section,
        "https://www.nj.gov/treasury/taxation/pdf/current/njtaxratesch.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S124: the New Jersey Division of Taxation's GIT-1 & 2, Retirement Income.
pub fn s124(section: &str) -> Citation {
    cite(
        "New Jersey Division of Taxation, GIT-1 & 2 (S124)",
        section,
        "https://www.nj.gov/treasury/taxation/pdf/pubs/tgi-ee/git1&2.pdf",
        STATE_RESEARCH_READ,
    )
}

/// S127: Code of Virginia §58.1-320, the rates.
pub fn s127(section: &str) -> Citation {
    cite(
        "Code of Virginia §58.1-320 (S127)",
        section,
        "https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-320/",
        STATE_RESEARCH_READ,
    )
}

/// S128: Code of Virginia §58.1-321(A), the filing threshold.
pub fn s128(section: &str) -> Citation {
    cite(
        "Code of Virginia §58.1-321 (S128)",
        section,
        "https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-321/",
        STATE_RESEARCH_READ,
    )
}

/// S132: Code of Virginia §58.1-322.03, the deductions.
pub fn s132(section: &str) -> Citation {
    cite(
        "Code of Virginia §58.1-322.03 (S132)",
        section,
        "https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-322.03/",
        STATE_RESEARCH_READ,
    )
}

/// One citation for a rule two sources state together, as us.md cites it `[A; B]`: both documents
/// and both sections, in order, with the first's link and the later reading date.
pub fn both(first: Citation, second: Citation) -> Citation {
    let read = if second.read > first.read { second.read } else { first.read };
    Citation {
        document: format!("{}; {}", first.document, second.document),
        section: format!("{}; {}", first.section, second.section),
        url: first.url,
        read,
    }
}
