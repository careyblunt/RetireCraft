# US rule specification

**Parts 1 and 2.** Issue #62. Part 1 covers the federal income tax structure and decumulation (§1–§6). Part 2 covers the rest of docs/07 Appendix B in §11–§19: contributions, Social Security, capital losses and property sales, windfalls, targets and the ACA ceiling, Medicare and IRMAA, state tax, milestones, and the scheduled changes found. Part 2 sections are numbered from §11 and placed before the back matter. The shared back matter is §7 (Appendix E), §8 (where the traits fall short), §9 (open questions) and §10 (what the pack doesn't model). The numbering follows `docs/rules/uk.md`, so "§8 U1" and "§9 Q3" mean the same kind of thing in both specs.

**Contents.** §0 Sources · §1 The tax year, ages and dates · §2 Filing status · §3 Federal income tax · §4 Account kinds, how withdrawals are taxed, and access · §5 Required minimum distributions and Roth conversions · §6 On death: what a surviving spouse inherits · §11 Contributions · §12 Social Security · §13 Capital losses and property sales · §14 Windfalls · §15 Targets and the ACA ceiling · §16 Medicare and IRMAA · §17 State income tax · §18 Milestones · §19 Scheduled changes and proposals · **§20 Default assumptions for a new plan** · **§21 Life expectancy default for a new plan** · §7 Appendix E · §8 Seams · §9 Open questions · §10 What it doesn't model.

This is the cited source of truth for the US pack (docs/07 P4, R4, R21, Appendix B). It contains no code and no figures file. Every rule and figure carries a citation `[Sn]` to the source list in §0, with the section or page read. **Part 1's sources (S1–S33) were read on 2026-12-02; part 2's (S34–S88) on 2026-12-02 or 2026-12-03. The state research (issue #73) read S89–S140 and re-read S68, S69, S70 and S86 on 2026-12-03.** **The default assumptions (§20, §21; issue #593) read S145–S150 on 2026-12-21.** Nothing here is taken from memory, and eelozano's US rules (`vendor/eelozano/crates/`) were used only as a list of what to look up. Where a source could not be fetched, or a point could not be confirmed, the item is left open and listed in §9.

**Conventions**
- **†** marks an item that docs/07 Appendix B singles out, or one where a Verifier could easily go wrong. The lead reads every † item against its source (§16.2).
- **Model at 1.0** says which hook in docs/07 §6.1 (as now coded in `crates/core/src/juris.rs`) the rule belongs to, and what pack state it needs. **⚠ Seam** marks something the traits, as coded, seem unable to express. §8 collects them.
- **Law / proposed.** "Law" means an enacted statute, a final regulation, or IRS guidance that describes one. A proposal is not a scheduled change (§6.4) and is listed as an open question.
- **Years.** The US tax year is the calendar year (§1). "2026" means the tax year 2026. Figures are given for 2026 [S1] and for 2027, which the IRS published on 5 November 2026 [S2; S3]. 2026 is the latest built-in year until the Verifier has read the 2027 tables in the IRB text itself (§9 Q4).
- **Amounts.** "Taxable income" is adjusted gross income (AGI) less the standard deduction and the other deductions §63(b) allows to a person who does not itemise [S7 §63(b)]. Bracket limits are always limits on taxable income.
- **Rounding.** The statute rounds each *inflation increase* down to a multiple of $50 (or $25 where §3.3 says so) when the IRS sets a year's figures [S5 §1(f)(7); S7 §63(c)(7)(B)]. No rounding of tax itself was found for the rate schedules; the model computes tax in `f64` without rounding (P8). See §3.3 on the Tax Table, which does round in effect.
- **US federal works are public domain.** The rules are stated in our own words anyway; a few short phrases are quoted where the wording matters. No `ATTRIBUTION.md` row is needed.
- **How sources were read.** IRS PDFs were downloaded from irs.gov and read through `pdftotext`. Statutes were read on law.cornell.edu (LII), because every section page on uscode.house.gov returned "Page Not Found" on 2026-12-02 (the site said it was "operating in a temporary format" and was "current through Public Law 119-149 (November 23, 2026)"). Regulations were read on ecfr.gov. The lead accepted the LII text as read (§9 Q15). The check is repeated against an official copy when one can be fetched (§9 Q42).
- **Official Code copy (#73, 2026-12-03; §9 Q42).** uscode.house.gov section pages still return "Page Not Found", but its download page serves the release point for Title 26, "current through Public Law 119-149 (November 23, 2026)" [S98]. That is an official copy. Spot checks against it: §151(d)(5)(C) ($6,000, 6% over $75,000 / $150,000, before 2029), §63(c)(7) ($15,750, indexed after 2025), §1(j)(1) and §1411(b) read as the spec states. The source credits of §§1, 2, 36B, 72, 86, 102, 121, 151, 219, 223, 401, 402, 402A, 408, 408A, 414, 415, 457, 1014, 1211, 1212, 1222, 1411, 4974, 6013 and 7703 show **no amendment after Pub. L. 119-21**, except §63: Pub. L. 119-108 §2(c) (11 September 2026) added §63(b)(8), a deduction for qualified net disaster losses, from 2025. That deduction is not modelled (§10). govinfo.gov now answers, but its newest US Code edition for Title 26 is 2024, which predates Pub. L. 119-21, so it was not used. Title 42 was not downloaded; the Social Security sections remain checked against LII only.

---

## 0. Sources

S1–S33 read 2026-12-02; S34–S88 read 2026-12-02 or 2026-12-03; S89–S140 read 2026-12-03 (issue #73), when S68, S69, S70 and S86 were also read again. S145–S150 read 2026-12-21 (issue #593). "Edition" is the date or year the document itself shows.

| Id | Document | URL | Edition |
|---|---|---|---|
| S1 | Rev. Proc. 2025-32 (2026 inflation-adjusted items, and changes made by Public Law 119-21): §1, §2.01, §2.08, §4.01 (Tables 1–4), §4.03, §4.14 | https://www.irs.gov/pub/irs-drop/rp-25-32.pdf | items "as in effect on October 9, 2025" |
| S2 | Rev. Proc. 2026-35 (2027 inflation-adjusted items): §1, §3.01 (Tables 1–4), §3.03, §3.15, §4.01 | https://www.irs.gov/pub/irs-drop/rp-26-35.pdf | §1 of the PDF reads "as in effect on [Release Date, 2026]" (an unfilled placeholder; see S4) |
| S3 | IRS news release IR-2026-133, "IRS releases tax inflation adjustments for tax year 2027…" | https://www.irs.gov/newsroom/irs-releases-tax-inflation-adjustments-for-tax-year-2027-taxpayers-continue-to-benefit-from-the-working-families-tax-cuts | Nov. 5, 2026 |
| S4 | Internal Revenue Bulletin 2026-48, Highlights (Rev. Proc. 2026-35 at page 988) | https://www.irs.gov/irb/2026-48_irb | November 23, 2026; Highlights say "as in effect on November 5, 2026". Only the first 100,000 characters of the page were read; the tables were read in S2 |
| S5 | 26 U.S.C. §1 (f)(2)–(3), (f)(7), (h)(1), (h)(3), (j)(1)–(3), (j)(5) | https://www.law.cornell.edu/uscode/text/26/1 | LII; credits end with Pub. L. 119–21 §70101 |
| S6 | 26 U.S.C. §2(a), surviving spouse | https://www.law.cornell.edu/uscode/text/26/2 | LII |
| S7 | 26 U.S.C. §63(b), (c)(1)–(4), (c)(7), (f) | https://www.law.cornell.edu/uscode/text/26/63 | LII |
| S8 | 26 U.S.C. §151(d)(5)(C), deduction for seniors, and the effective-date note to Pub. L. 119–21 §70103(c) | https://www.law.cornell.edu/uscode/text/26/151 | LII |
| S9 | 26 U.S.C. §6013(a), joint returns | https://www.law.cornell.edu/uscode/text/26/6013 | LII |
| S10 | 26 U.S.C. §7703(a), determination of marital status | https://www.law.cornell.edu/uscode/text/26/7703 | LII |
| S11 | 26 U.S.C. §1411, net investment income tax | https://www.law.cornell.edu/uscode/text/26/1411 | LII |
| S12 | 26 U.S.C. §72(t)(1), (2)(A), (3)(A), (6), (9), (10) | https://www.law.cornell.edu/uscode/text/26/72 | LII |
| S13 | 26 U.S.C. §4974(a)–(c) | https://www.law.cornell.edu/uscode/text/26/4974 | LII |
| S14 | 26 U.S.C. §401(a)(9)(B)(iv), (a)(9)(C)(i) and (v); §401(k)(2)(B)(i) | https://www.law.cornell.edu/uscode/text/26/401 | LII |
| S15 | 26 U.S.C. §402A(c)(4), (d)(2), (d)(4), (d)(5) | https://www.law.cornell.edu/uscode/text/26/402A | LII |
| S16 | 26 U.S.C. §408(d)(1)–(3), including (d)(3)(E) and (G) | https://www.law.cornell.edu/uscode/text/26/408 | LII |
| S17 | 26 U.S.C. §408A(d)(1)–(4) | https://www.law.cornell.edu/uscode/text/26/408A | LII |
| S18 | 26 U.S.C. §457(a)(1), (d)(1)(A) | https://www.law.cornell.edu/uscode/text/26/457 | LII |
| S19 | 26 U.S.C. §223(f)(1), (2), (4), (8) | https://www.law.cornell.edu/uscode/text/26/223 | LII |
| S20 | 26 U.S.C. §1014(a) | https://www.law.cornell.edu/uscode/text/26/1014 | LII |
| S21 | 26 U.S.C. §1222(3) | https://www.law.cornell.edu/uscode/text/26/1222 | LII |
| S22 | 26 CFR 1.401(a)(9)-2, distributions during the employee's lifetime; required beginning date; applicable age | https://www.ecfr.gov/current/title-26/section-1.401(a)(9)-2 | as amended by T.D. 10001, 89 FR 58907, July 19, 2024 |
| S23 | 26 CFR 1.401(a)(9)-5(a)–(d), RMDs from defined contribution plans | https://www.ecfr.gov/current/title-26/section-1.401(a)(9)-5 | eCFR current |
| S24 | 26 CFR 1.401(a)(9)-9(c), Uniform Lifetime Table | https://www.ecfr.gov/current/title-26/section-1.401(a)(9)-9 | eCFR current; applies to distribution calendar years from 1 January 2022 |
| S25 | 26 CFR 1.408-8(b), (c), (e), RMDs from IRAs | https://www.ecfr.gov/current/title-26/section-1.408-8 | eCFR current |
| S26 | IRS Publication 501 (2025), "Dependents, Standard Deduction, and Filing Information": Married persons (spouse died during the year), Qualifying Surviving Spouse, Higher Standard Deduction for Age, Spouse 65 or Older | https://www.irs.gov/pub/irs-pdf/p501.pdf | 2025 |
| S27 | IRS Publication 554 (2025), "Tax Guide for Seniors": What's New; Enhanced Deduction for Seniors (p. 24–25) | https://www.irs.gov/pub/irs-pdf/p554.pdf | 2025 |
| S28 | Instructions for Form 1040 (2025): line 16 and the Qualified Dividends and Capital Gain Tax Worksheet (p. 38); the 2025 Tax Table (p. 68, example); Instructions for Schedule 1-A, Part V | https://www.irs.gov/pub/irs-pdf/i1040gi.pdf | dated Feb 25, 2026 (the 2026 edition was not yet published) |
| S29 | Schedule 1-A (Form 1040) 2026, "Additional Deductions", Parts I and V | https://www.irs.gov/pub/irs-pdf/f1040s1a.pdf | 2026 |
| S30 | Instructions for Form 8960 (2025), threshold amounts | https://www.irs.gov/pub/irs-pdf/i8960.pdf | 2025 |
| S31 | IRS Publication 575 (2025), "Pension and Annuity Income": Fully Taxable Payments; designated Roth accounts; Tax on Early Distributions (separation from service); Tax on Excess Accumulation (required beginning date) | https://www.irs.gov/pub/irs-pdf/p575.pdf | 2025 |
| S32 | IRS Publication 590-B (2025), "Distributions from IRAs": Inherited from spouse; ordinary income; surviving spouse as sole designated beneficiary | https://www.irs.gov/pub/irs-pdf/p590b.pdf | 2025 |
| S33 | IRS Publication 969 (2025), "Health Savings Accounts…": exceptions to the additional tax; spouse as designated beneficiary | https://www.irs.gov/pub/irs-pdf/p969.pdf | 2025 |
| S34 | Notice 2025-67, 2026 amounts relating to retirement plans and IRAs | https://www.irs.gov/pub/irs-drop/n-25-67.pdf | 2025 (2026 limits) |
| S35 | Notice 2026-66, 2027 amounts relating to retirement plans and IRAs | https://www.irs.gov/pub/irs-drop/n-26-66.pdf | 2026 (2027 limits) |
| S36 | Rev. Proc. 2025-19, 2026 HSA and HDHP amounts, §2.01 | https://www.irs.gov/pub/irs-drop/rp-25-19.pdf | 2025 |
| S37 | Rev. Proc. 2026-24, 2027 HSA and HDHP amounts | https://www.irs.gov/pub/irs-drop/rp-26-24.pdf | 2026 |
| S38 | IRS news release IR-2025-91, "Treasury, IRS issue final regulations on new Roth catch-up rule, other SECURE 2.0 Act provisions" | https://www.irs.gov/newsroom/treasury-irs-issue-final-regulations-on-new-roth-catch-up-rule-other-secure-2point0-act-provisions | Sept. 15, 2025 |
| S39 | 26 U.S.C. §402(g)(1), (g)(3); §402(h)(1)–(2) | https://www.law.cornell.edu/uscode/text/26/402 | LII |
| S40 | 26 U.S.C. §414(v)(2), (3)(A), (5), (6), (7) | https://www.law.cornell.edu/uscode/text/26/414 | LII |
| S41 | 26 U.S.C. §415(c)(1) | https://www.law.cornell.edu/uscode/text/26/415 | LII |
| S42 | 26 U.S.C. §219(b)(1), (b)(5), (c) (opening only), (g)(1)–(3) | https://www.law.cornell.edu/uscode/text/26/219 | LII |
| S43 | 26 U.S.C. §408A(c)(3) | https://www.law.cornell.edu/uscode/text/26/408A | LII |
| S44 | 26 U.S.C. §223(b)(1)–(3), (b)(7) | https://www.law.cornell.edu/uscode/text/26/223 | LII |
| S45 | 26 U.S.C. §457(b)(2)–(3), (c) | https://www.law.cornell.edu/uscode/text/26/457 | LII |
| S46 | 26 U.S.C. §408(p)(2) (SIMPLE employer contributions) | https://www.law.cornell.edu/uscode/text/26/408 | LII |
| S47 | 26 U.S.C. §86(a)–(d) | https://www.law.cornell.edu/uscode/text/26/86 | LII |
| S48 | 26 U.S.C. §121(a), (b)(1)–(5), (d)(7) | https://www.law.cornell.edu/uscode/text/26/121 | LII |
| S49 | 26 U.S.C. §1211(b) | https://www.law.cornell.edu/uscode/text/26/1211 | LII |
| S50 | 26 U.S.C. §1212(b) | https://www.law.cornell.edu/uscode/text/26/1212 | LII |
| S51 | 26 U.S.C. §102(a)–(b) | https://www.law.cornell.edu/uscode/text/26/102 | LII |
| S52 | 26 U.S.C. §36B(b)(3)(A)(iii), (c)(1)(A) and (E), (d)(2)(B), (d)(3); amendment and effective-date notes for Pub. L. 119-21 §§71301–71305 | https://www.law.cornell.edu/uscode/text/26/36B | LII, read 2026-12-03; latest amendment shown is Pub. L. 119-21 |
| S53 | Rev. Proc. 2025-25, 2026 applicable percentage table and required contribution percentage, §.01–.02 | https://www.irs.gov/pub/irs-drop/rp-25-25.pdf | 2025 |
| S54 | 42 U.S.C. §402 (Social Security Act §202)(e)(2), (k)(3), (q)(1), (q)(8)–(9), (w) | https://www.law.cornell.edu/uscode/text/42/402 | LII |
| S55 | 42 U.S.C. §415(i)(1)–(2) (cost-of-living increases) | https://www.law.cornell.edu/uscode/text/42/415 | LII |
| S56 | 42 U.S.C. §416(l) (retirement age; early retirement age) | https://www.law.cornell.edu/uscode/text/42/416 | LII; credits end with Pub. L. 108-203 |
| S57 | 20 CFR 404.2(c)(4), attainment of age | https://www.ecfr.gov/current/title-20/section-404.2 | eCFR current |
| S58 | 42 U.S.C. §1395r(i)(4) (income-related premium; MAGI; taxable year used) | https://www.law.cornell.edu/uscode/text/42/1395r | LII |
| S59 | 42 U.S.C. §426(a) | https://www.law.cornell.edu/uscode/text/42/426 | LII |
| S60 | CMS fact sheet, "2026 Medicare Parts A & B Premiums and Deductibles" | https://www.cms.gov/newsroom/fact-sheets/2026-medicare-parts-b-premiums-deductibles | Nov. 14, 2025 |
| S61 | CMS fact sheet, "2027 Medicare Parts A & B Premiums and Deductibles" | https://www.cms.gov/newsroom/fact-sheets/2027-medicare-parts-b-premiums-deductibles | Nov. 17, 2026 |
| S62 | Census Bureau release CB26-20, "U.S. Population Growth Slows Due to Historic Decline in Net International Migration" | https://www.census.gov/newsroom/press-releases/2026/population-growth-slows.html | Jan. 27, 2026 |
| S63 | Census Bureau table NST-EST2025-POP, state population estimates, July 1, 2025 | https://www2.census.gov/programs-surveys/popest/tables/2020-2025/state/totals/NST-EST2025-POP.xlsx | January 2026 (Vintage 2025) |
| S64 | Census Bureau, population estimates release schedule | https://www.census.gov/programs-surveys/popest/about/schedule.html | revised July 30, 2026 |
| S65 | California FTB, 2026 California Tax Rate Schedules | https://www.ftb.ca.gov/forms/2026/2026-540-tax-rate-schedules.pdf | 2026 |
| S66 | California FTB, Tax News October 2026, "2026 Indexing" | https://www.ftb.ca.gov/about-ftb/newsroom/tax-news/2026/10.html | Oct. 2026 |
| S67 | California FTB, 2025 Form 540 booklet: Filing Status; line 62 (Behavioral Health Services Tax); AGI Limitation Worksheet; Schedule CA (540) instructions, lines 4–7 | https://www.ftb.ca.gov/forms/2025/2025-540-booklet.pdf | 2025 (REV 04-26) |
| S68 | New York Tax Law §601(a)(1)(B)(vii)–(ix), (c)(1)(B)(vii)–(ix), (d-5)–(d-7) | https://legislation.nysenate.gov/pdf/laws/TAX601 (first read at https://www.nysenate.gov/legislation/laws/TAX/601) | no date printed; current text served 2026-12-03, including L.2025 ch.59 Part B. **Read verbatim 2026-12-03 (#73)**; first read 2026-12-02 through a fetch summary. The "revision 2025-07-11" given before could not be confirmed |
| S69 | New York Tax Law §612(a), (c)(3), (c)(3-a), (c)(3-b), (c)(3-c), (c)(48) | https://legislation.nysenate.gov/pdf/laws/TAX612 (first read at https://www.nysenate.gov/legislation/laws/TAX/612) | no date printed; includes the L.2026 ch.59 amendments. **Read verbatim 2026-12-03 (#73)**; first read through a fetch summary |
| S70 | New York IT-201-I (2025), Instructions for Form IT-201: Item A; lines 26, 29 (including Married taxpayers and Beneficiaries); standard deduction table; rate schedule p. 33; tax computation worksheets 1–11, pp. 34–37 (#73) | https://www.tax.ny.gov/pdf/current_forms/it/it201i.pdf | 2025 |
| S71 | New York DTF, "Recent legislation" (FY 2027 tax expenditure report page) | https://www.tax.ny.gov/data/stats/ter/fiscal-year27/recent-legislation.htm | Feb. 18, 2026 |
| S72 | Pennsylvania Tax Reform Code of 1971 (Act 2), §§301, 302 | https://www.palegis.us/statutes/unconsolidated/law-information/view-statute?txtType=PDF&SessYr=1971&ActNum=0002.&SessInd=0 | current text, no date printed |
| S73 | Pennsylvania 2025 PA-40 Instructions, pp. 1, 7 | https://www.pa.gov/content/dam/copapwp-pagov/en/revenue/documents/formsandpublications/formsforindividuals/pit/documents/2025/2025_pa-40in.pdf | 2025 |
| S74 | Pennsylvania DOR, PA Personal Income Tax Guide (Brief Overview; Gross Compensation; Net Gains) and the tax forgiveness page | https://www.pa.gov/en/agencies/revenue/forms-and-publications/pa-personal-income-tax-guide/gross-compensation.html ; https://www.pa.gov/en/agencies/revenue/resources/tax-types-and-information/personal-income-tax/tax-forgiveness.html | no page date |
| S75 | Illinois 2025 IL-1040 Instructions: What's New; lines 1, 5, 10; Line B | https://tax.illinois.gov/content/dam/soi/en/web/tax/forms/incometax/documents/currentyear/individual/il-1040-instr.pdf | 2025 |
| S76 | Illinois Booklet IL-700-T, Illinois Withholding Tax Tables, effective January 1, 2026 | https://tax.illinois.gov/content/dam/soi/en/web/tax/forms/withholding/documents/currentyear/il-700-t.pdf | 2026 |
| S77 | Illinois Publication 120, Retirement Income | https://tax.illinois.gov/content/dam/soi/en/web/tax/research/publications/pubs/documents/pub-120.pdf | R-12/25 |
| S78 | Ohio 2025 IT 1040 booklet, pp. 10–11, 15–18, 20–26, 28–29, 44 | https://dam.assets.ohio.gov/image/upload/tax.ohio.gov/forms/ohio_individual/individual/2025/it1040-booklet.pdf | "accurate as of November 27, 2025" |
| S79 | Ohio Department of Taxation, Annual Tax Rates (2005–2025) | https://tax.ohio.gov/individual/resources/annual-tax-rates | no page date; read again 2026-12-03 (HTTP 200); covers 2005–2025 only |
| S80 | Revised Code of Washington 82.87.020, 82.87.040, 82.87.050, 82.87.060 | https://app.leg.wa.gov/RCW/default.aspx?cite=82.87.040 (and .020, .050, .060) | current |
| S81 | Washington DOR, "Do you owe capital gains tax?" (standard deduction by year) | https://dor.wa.gov/taxes-rates/other-taxes/capital-gains-tax/do-you-owe-capital-gains-tax | no page date |
| S82 | Washington DOR, Summary of 2026 Legislation, pp. 7, 11 | https://dor.wa.gov/sites/default/files/2026-04/2026_Legislative_Report.pdf | April 2026 |
| S83 | Tennessee DOR, Hall Income Tax Manual | https://www.tn.gov/content/dam/tn/revenue/documents/tax_manuals/august-2022/Hall-Income-Tax.pdf | August 2022 |
| S84 | Florida DOR, brochure GT-800025 (new residents) | https://floridarevenue.com/Forms_library/current/brochure/gt800025.pdf | opened in full 2026-12-03 by the Citation Checker (first read as a search excerpt) |
| S85 | Nevada Department of Taxation, "Income Tax in Nevada" | https://tax.nv.gov/about-nevada-department-of-taxation/income-tax-in-nevada/ | opened in full 2026-12-03 by the Citation Checker (first read as a search excerpt) |
| S86 | Texas Constitution Art. 8 §24-a (and §24-b) | https://tcss.legis.texas.gov/resources/CN/htm/CN.8.htm (the document file that the viewer at https://statutes.capitol.texas.gov/docviewer/?docName=CN.8.24-a.htm loads; a PDF is at …/CN/pdf/CN.8.pdf) | §24-a "Added Nov. 5, 2019"; §24-b "Added Nov. 4, 2025". **Read verbatim 2026-12-03 (#73)** on the Texas Legislature's own file server. Before that it was not opened, because the viewer is a script shell (§9 Q41) |
| S87 | Alaska DOR Tax Division, annual report (history of the individual income tax) | https://tax.alaska.gov/programs/programs/reports/AnnualReport.aspx?Year=2021 | opened in full 2026-12-03 by the Citation Checker (first read as a search excerpt) |
| S88 | South Dakota DOR, individual taxes | https://dor.sd.gov/individuals/taxes/ | opened in full 2026-12-03 by the Citation Checker (first read as a search excerpt) |
| S89 | New York Laws of 2025 ch. 59 (S.3009-C/A.3009-C), Part B §§1–9: the §601 tables for 2026–2033 and (d-5)–(d-7) | https://legislation.nysenate.gov/pdf/bills/2025/S3009C ; status https://nyassembly.gov/leg/?default_fld=&bn=A03009&term=2025&Actions=Y | "05/09/2025 signed chap.59"; read verbatim 2026-12-03 |
| S90 | New York Tax Law §614(a), (b), (f), standard deduction | https://legislation.nysenate.gov/pdf/laws/TAX614 | no date printed; read verbatim 2026-12-03 |
| S91 | New York Tax Law §601-a, cost-of-living adjustment | https://legislation.nysenate.gov/pdf/laws/TAX601-A | no date printed; read verbatim 2026-12-03 |
| S92 | New York Laws of 2026 ch. 59 (S.9009-C/A.10009-C): checked for amendments to §§601, 612, 614 | https://legislation.nysenate.gov/pdf/bills/2025/S9009C ; status https://nyassembly.gov/leg/?default_fld=&bn=A10009&term=2025&Summary=Y&Actions=Y | "05/28/2026 SIGNED CHAP.59"; read verbatim 2026-12-03 |
| S93 | New York NYS-50-T-NYS, withholding tax tables and methods, p. 3 | https://www.tax.ny.gov/pdf/publications/withholding/nys50_t_nys.pdf | (1/26), effective 1 January 2026; read verbatim 2026-12-03 |
| S94 | Illinois DOR, Income Tax Rates; Individual Income Tax Rates for Prior Years | https://tax.illinois.gov/research/taxrates/income.html ; https://tax.illinois.gov/research/taxrates/individualprioryears.html | no page date; read verbatim 2026-12-03 |
| S95 | Illinois DOR question and answer 851, "What is the Illinois personal exemption allowance?" | https://tax.illinois.gov/questionsandanswers/answer.851.html | no page date; covers 2025 and 2026; read verbatim 2026-12-03 |
| S96 | State of Wyoming, "About Wyoming" (Wyoming's Economy) | https://www.wyo.gov/about-wyoming | no page date; read verbatim 2026-12-03 |
| S97 | Wyoming Legislature, LSO Legal and Budget/Fiscal Divisions, "Wyoming Statutory Tax Structure: Title 39" (interim committee material), p. 9, "Wyoming Tax Rates and Collections" | https://wyoleg.gov/InterimCommittee/2025/03-202506032-01WyomingtaxstructureratesandcollectionsJune32025.pdf | June 3, 2025; read verbatim 2026-12-03 |
| S98 | United States Code, Title 26, release point 119-149 (one HTML file, PRELIMusc26.htm) | https://uscode.house.gov/download/releasepoints/us/pl/119/149/htm_usc26@119-149.zip | "current through Public Law 119-149 (November 23, 2026)"; downloaded and read 2026-12-03 |
| S99 | Georgia DOR, 2025 IT-511 Individual Income Tax booklet: p. 9 (What's New), p. 14, p. 15 (filing status), pp. 16–17 (lines 8–16), pp. 21–22 (subtractions), p. 24 (retirement income exclusion) | https://dor.georgia.gov/document/document/2025-it-511-individual-income-tax-booklet/download | 2025; read verbatim 2026-12-03 |
| S100 | Georgia Form 500 (2025): Schedule 1 p. 1 lines 7a–7f; p. 2 Retirement Income Exclusion worksheet lines 1–17 and footnote | https://apps.dor.ga.gov/FillableForms/webpdf/examples/2025GA500.pdf (linked from https://dor.georgia.gov/2025-500-individual-income-tax-return) | Rev. 07/09/25; read verbatim 2026-12-03 |
| S101 | Georgia HB 463 (2026), Act 465, "Georgia Economic Growth and Tax Relief Act of 2026", as passed: §2-1 (O.C.G.A. §48-7-20(a.1)), §2-2 (§48-7-26(b)), §2-3 (§48-7-27(a)(1), (1.1), (5)(A)(xii)–(xiv)), §2-4, §5-1 | https://www.legis.ga.gov/api/legislation/document/20252026/249080 (also https://gov.georgia.gov/document/2026-signed-legislation/hb-463/download) | "26 HB 463/AP"; read verbatim 2026-12-03. The text extraction loses strike-through and underlining |
| S102 | Georgia Office of Legislative Counsel, Summary of General Statutes Enacted, 2026 session: Act 465 (HB 463) p. 43; Act 374 (HB 1000) p. 41 | https://www.legis.ga.gov/api/document/docs/default-source/general-statutes/sumdoc2026_finalb6de4f3e-b2e8-49d5-bc38-34c4f39c2207.pdf | 2026; read verbatim 2026-12-03 |
| S103 | Georgia DOR, Employer's Tax Guide 2026: p. 3 (What's New for Tax Year 2026) | https://dor.georgia.gov/document/document/2026-employers-tax-guide-updated-september-2026/download | revised September 2026; read verbatim 2026-12-03 |
| S104 | Georgia DOR, "Important Tax Updates": 2026 Income Tax Changes | https://dor.georgia.gov/taxes/important-tax-updates | no page date; read verbatim 2026-12-03 |
| S105 | Georgia HB 1437 (2022), as passed: §2-3 (§48-7-27(a)(5)(E)(i), $5,000 of earned income); §5-1(a) | https://gov.georgia.gov/document/2022-signed-legislation/hb-1437/download | "22 HB 1437/AP"; read verbatim 2026-12-03 |
| S106 | Georgia HB 111 (2025), as passed: §1 (§48-7-20(a.1), 5.19%) | https://gov.georgia.gov/document/2025-signed-legislation/hb-111/download | "25 LC 59 0028-EC/AP"; read verbatim 2026-12-03 |
| S107 | Georgia DOR, "Retirement Income Exclusion" | https://dor.georgia.gov/retirement-income-exclusion | no page date; read verbatim 2026-12-03 |
| S108 | Georgia DOR, "Retirees - FAQ" | https://dor.georgia.gov/retirees-faq | no page date; read verbatim 2026-12-03; still says $4,000 of earned income (out of date) |
| S109 | Ga. Comp. R. & Regs. 560-7-4-.02, retirement income exclusion | https://rules.sos.ga.gov/gac/560-7-4 | read 2026-12-03 **through a fetch summary** (curl was refused, 403); gives $4,000 of earned income (out of date) |
| S110 | Georgia HB 266 (2025), as passed: §1 (§48-7-27(a)(5.1), military retirement), §3 | https://gov.georgia.gov/document/2025-signed-legislation/hb-266/download | "25 HB 266/AP"; read verbatim 2026-12-03 |
| S111 | Georgia DOR, "Georgia Standard Deductions Increases" | https://dor.georgia.gov/georgia-standard-deductions-increases | no page date; read verbatim 2026-12-03 |
| S112 | Georgia DOR, 2024 IT-511 booklet, p. 9 (What's New) | https://dor.georgia.gov/document/document/2024-it-511-individual-income-tax-booklet/download | 2024; read verbatim 2026-12-03 |
| S113 | North Carolina DOR, D-401 2025 Individual Income Tax Instructions: p. 7, p. 12 (lines 1–6), p. 14 (lines 11, 15), pp. 17–20 (Schedule S lines 17–41), pp. 22–23 | https://www.ncdor.gov/2025-d-401-individual-income-tax-instructions/open | 2025; read verbatim 2026-12-03 |
| S114 | North Carolina DOR, "Tax Rate Schedules" | https://www.ncdor.gov/taxes-forms/tax-rate-schedules | no page date; read verbatim 2026-12-03 |
| S115 | North Carolina DOR, "2023 Personal Taxes Law Changes": G.S. 105-153.7(a), (a1) as enacted by S.L. 2023-134 s. 42.1.(a) | https://www.ncdor.gov/taxes-forms/information-tax-professionals/revenue-laws/2023-tax-law-changes/2023-personal-taxes-law-changes | no page date; read verbatim 2026-12-03 |
| S116 | North Carolina DOR, "2025 Personal Taxes Law Changes": G.S. 105-153.7(a) | https://www.ncdor.gov/taxes-forms/information-tax-professionals/revenue-laws/2025-tax-law-changes/2025-personal-taxes-law-changes | no page date; read verbatim 2026-12-03 |
| S117 | North Carolina DOR, NC-30, 2026 Income Tax Withholding Tables and Instructions for Employers: p. 1 (New for 2026), p. 6 | https://www.ncdor.gov/income-tax-withholding-tables-and-instructions-employers/open | marked "11-25"; read verbatim 2026-12-03 |
| S118 | North Carolina DOR, "Important Notice: Impact of Recently Enacted Laws on North Carolina Individual and Corporate Income Tax Returns" | https://www.ncdor.gov/taxes-forms/information-tax-professionals/tax-bulletins-directives-and-other-important-notices/important-notices-and-frequently-asked-questions-personal-taxes/important-notice-impact-recently-enacted-laws-north-carolina-individual-and-corporate-income | 23 July 2026, updated 9 October 2026; read verbatim 2026-12-03 |
| S119 | North Carolina DOR, "FAQs Regarding Recent Session Law Changes": Q1–Q6, Q10–Q12, Q15 | https://www.ncdor.gov/taxes-forms/corporate-income-franchise-tax/frequently-asked-questions-and-important-notices/faqs-regarding-recent-session-law-changes | 11 September 2026, updated 9 October 2026; read verbatim 2026-12-03 |
| S120 | North Carolina DOR, Biennial Tax Expenditure Report 2025: individual income tax, PDF pp. 44, 45, 49 | https://www.ncdor.gov/documents/reports/north-carolina-biennial-tax-expenditure-report-2025pdf/open | January 2026; read verbatim 2026-12-03 |
| S121 | New Jersey Division of Taxation, 2025 NJ-1040 instructions: pp. 3, 6–8, 12–16, 20–23 (lines 27–30, the line 28a chart, Worksheet D), lines 39–43, p. 54, p. 63 (rate schedules) | https://www.nj.gov/treasury/taxation/pdf/current/1040i.pdf | 2025; read verbatim 2026-12-03 |
| S122 | New Jersey Division of Taxation, "Income Tax Rates" | https://www.nj.gov/treasury/taxation/taxtables.shtml | "Last Updated: Monday, 09/28/26"; read verbatim 2026-12-03 |
| S123 | New Jersey Tax Rate Schedules, "2020 and After" (Tables A and B) | https://www.nj.gov/treasury/taxation/pdf/current/njtaxratesch.pdf | headed 2020; read verbatim 2026-12-03 |
| S124 | New Jersey Division of Taxation, GIT-1 & 2, Retirement Income: pp. 3–4, 8–11, 14–15, 18–25 | https://www.nj.gov/treasury/taxation/pdf/pubs/tgi-ee/git1&2.pdf | January 2026; read verbatim 2026-12-03 |
| S125 | New Jersey Division of Taxation, "Retirement Income Exclusions" | https://www.nj.gov/treasury/taxation/njit7.shtml | "Last Updated: Monday, 09/28/26"; read verbatim 2026-12-03 |
| S126 | New Jersey Division of Taxation, 2025 Tax Updates handout | https://www.nj.gov/treasury/taxation/pdf/help/2025-update-handout.pdf | 2025; read verbatim 2026-12-03 |
| S127 | Code of Virginia §58.1-320 (rates) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-320/ | history ends 1987, c. 9; read verbatim 2026-12-03 |
| S128 | Code of Virginia §58.1-321(A) (filing threshold) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-321/ | history ends 2020, c. 606; read verbatim 2026-12-03 |
| S129 | Code of Virginia §58.1-322 (Virginia taxable income) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-322/ | history ends 2017, c. 444; read verbatim 2026-12-03 |
| S130 | Code of Virginia §58.1-322.01 (additions) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-322.01/ | read verbatim 2026-12-03 |
| S131 | Code of Virginia §58.1-322.02 (subtractions 1, 3, 4, 11, 18, 24) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-322.02/ | history ends 2024, c. 217; read verbatim 2026-12-03 |
| S132 | Code of Virginia §58.1-322.03 (deductions 1(b), 2, 5) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-322.03/ | history includes 2026, c. 7 and 2026 Sp. Sess. I, c. 1; read verbatim 2026-12-03 |
| S133 | Code of Virginia §58.1-324 (married persons) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-324/ | read verbatim 2026-12-03 |
| S134 | Code of Virginia §58.1-301(B) (conformity to the Internal Revenue Code) | https://law.lis.virginia.gov/vacode/title58.1/chapter3/section58.1-301/ | conformity date 31 December 2025; read verbatim 2026-12-03 |
| S135 | Virginia Tax, 2025 Form 760 Resident Instructions: p. 1, pp. 9–12 (exemptions, filing status, age deduction worksheet, lines 11, 16, 17, Spouse Tax Adjustment worksheet), pp. 19–22, p. 35 (rate schedule) | https://www.tax.virginia.gov/sites/default/files/vatax-pdf/2025-760-instructions.pdf | 2025; read verbatim 2026-12-03 |
| S136 | Virginia Tax, 2025 Form 760, lines 1–17 | https://www.tax.virginia.gov/sites/default/files/taxforms/individual-income-tax/2025/760-2025.pdf | 2025; read verbatim 2026-12-03 |
| S137 | Virginia Tax, 2026 Form 760ES: §III rate schedule and worksheet lines 1–9 | https://www.tax.virginia.gov/sites/default/files/taxforms/individual-income-tax/2026/760es-2026.pdf | 2026; read verbatim 2026-12-03 |
| S138 | Virginia Tax, 2026 Legislative Summary, pp. 8–9 | https://www.tax.virginia.gov/sites/default/files/inline-files/2026-legislative-summary.pdf | July 6, 2026; read verbatim 2026-12-03 |
| S139 | Virginia Tax news, "New Virginia Tax Laws": Standard Deduction | https://tax.virginia.gov/news/new-virginia-tax-laws | July 7, 2026; read verbatim 2026-12-03 |
| S140 | Virginia Tax, "Deductions" | https://tax.virginia.gov/deductions | no page date; read verbatim 2026-12-03 |
| S141 | IRS Publication 590-A (2025), "Contributions to IRAs": Worksheet 1-2 line 4, Worksheet 2-2 line 8 (rounding of the phase-out) | https://www.irs.gov/pub/irs-pdf/p590a.pdf | 2025; cited in the review of #119, 2026-12-03 |
| S142 | IRS Publication 915 (2026), Social Security and Equivalent Railroad Retirement Benefits: Worksheet 1, Example 1 | https://www.irs.gov/publications/p915 | 2026 ("for use in preparing 2026 returns"); read 2026-12-03 for #82 |
| S143 | 26 CFR 1.1411-4(d)(2) (net gain may not be less than zero; losses allowable under §1211(b)) and (d)(3)(ii) Example 1 | https://www.ecfr.gov/current/title-26/section-1.1411-4 | eCFR current; read 2026-12-21 by the Verifier (#84, #578), and Example 1 re-read on LII by the #84 review |
| S144 | Instructions for Form 8960 (2025), lines 5a–5d (net gain or loss from disposition of property) | https://www.irs.gov/pub/irs-pdf/i8960.pdf | 2025; read 2026-12-21 by the Verifier (#84, #578) |
| S145 | The 2026 Annual Report of the Board of Trustees of the Federal Old-Age and Survivors Insurance and Federal Disability Insurance Trust Funds (House Document 119-163): Table II.C1 (p. 12); §V.A.5 and Tables V.A4 and V.A5 (pp. 108–110); §V.B (p. 111); §V.B.1, the CPI (p. 113); Table V.B1 (p. 118); §V.B.7, interest rates (p. 123); Table V.B2 (pp. 124–125). Page numbers are the report's printed ones | https://www.govinfo.gov/content/pkg/CDOC-119hdoc163/pdf/CDOC-119hdoc163.pdf (ssa.gov's copy, https://www.ssa.gov/oact/TR/2026/, returned 403) | transmitted 18 June 2026; read 2026-12-21 by the Rule Researcher for #593, through `pdftotext` |
| S146 | Federal Open Market Committee, "Statement on Longer-Run Goals and Monetary Policy Strategy": the paragraph on price stability (2 percent, PCE) | https://www.federalreserve.gov/monetarypolicy/files/FOMC_LongerRunGoals.pdf | adopted effective 24 January 2012, reaffirmed effective 27 January 2026; read 2026-12-21 for #593 |
| S147 | NCHS, National Vital Statistics Reports Vol. 75, No. 5, "United States Life Tables, 2024" (Arias, Xu and Tejada-Vera): Tables 1 (total population), 2 (males) and 3 (females), with their spreadsheets `Table01.xlsx`, `Table02.xlsx` and `Table03.xlsx` (column eₓ); and the NCHS life tables page listing the editions | https://www.cdc.gov/nchs/data/nvsr/nvsr75/nvsr75-05.pdf ; spreadsheets: https://ftp.cdc.gov/pub/Health_Statistics/NCHS/Publications/NVSR/75-05/Table01.xlsx (and `Table02.xlsx`, `Table03.xlsx`); editions: https://www.cdc.gov/nchs/products/life_tables.htm | web page last reviewed 25 August 2026, the report's own date not read (its PDF refused automated fetches; the spreadsheets were read); read 2026-12-21 for #593 |
| S148 | 29 CFR 2520.105-3, lifetime income disclosure for individual account plans: (b)(2)–(4), (c)(2), (c)(3) | https://www.ecfr.gov/current/title-29/subtitle-B/chapter-XXV/subchapter-C/part-2520/subpart-F/section-2520.105-3 (read through the eCFR versioner API, `…/api/versioner/v1/full/2026-12-17/title-29.xml?part=2520&section=2520.105-3`, because the page redirected to a bot check) | eCFR, Title 29 up to date as of 17 December 2026; read 2026-12-21 for #593 |
| S149 | Census Bureau, "Supplemental Poverty Measure: Technical Documentation": §4.2.1, Equivalence Scales, with footnote 21 (p. 10) | https://www2.census.gov/programs-surveys/supplemental-poverty-measure/datasets/spm/spm_techdoc.pdf | "Last Updated: 9-15-2026"; read 2026-12-21 for #593 |
| S150 | Census Bureau, "Poverty Thresholds for 2025 by Size of Family and Number of Related Children Under 18 Years", file `thresh25.xlsx`, and the historical thresholds page that links it | https://www2.census.gov/programs-surveys/cps/tables/time-series/historical-poverty-thresholds/thresh25.xlsx ; page: https://www.census.gov/data/tables/time-series/demo/income-poverty/historical-poverty-thresholds.html | page last revised 17 December 2026; read 2026-12-21 for #593 |

**Not used, and why.** uscode.house.gov section pages returned "Page Not Found" (see Conventions). 26 U.S.C. §402(c)(9) (spousal rollover from an employer plan), §72(e)(8) (pro-rata recovery of basis), 26 CFR 1.403(b)-6(e)(7) (aggregating 403(b) RMDs) and §1811 of the Social Security Act (the Medicare age that ends the HSA additional tax) were not read; where a rule depends on them the spec says so and relies only on what the IRS publication states. Pub. 590-A was downloaded but nothing in part 1 depends on it. **Part 2:** ssa.gov refused every automated request (HTTP 403) on 2026-12-02 and 2026-12-03, so no SSA page (the planner pages, the COLA page, the Trustees Report) is cited; the Social Security rules come from the Social Security Act on LII. IRS Publications 523, 550, 590-A and 915 were downloaded but the rules were taken from the statute. California's leginfo site and New Hampshire's revenue and legislature sites returned 403; codes.ohio.gov and ilga.gov refused connections; tn.gov HTML pages reset the connection. HHS poverty guidelines and the Federal Register are not on the source list and were not read. The lead decided that they are added as the source for `us.aca_ceiling_near` (§9 Q26).

**Not used in the default research (#593, 2026-12-21).** ssa.gov again refused every request (HTTP 403): the Trustees Report's own pages, the Office of the Chief Actuary's cohort and period life tables, and its memoranda. The report was read from its House Document copy on govinfo.gov [S145]. cbo.gov returned 403 for *The Budget and Economic Outlook: 2026 to 2036*, so no CBO figure is cited. The eCFR page for 29 CFR 2520.105-3 redirected to a bot check, so the regulation was read through the eCFR API [S148].

**Not reached in the state research (#73, 2026-12-03).**
- **Michigan: nothing.** Every michigan.gov page and PDF tried (the Treasury tax pages and the 2025 MI-1040 book) returned 403 to curl and to the fetch tool, and legislature.mi.gov refused the connection. So §17.12 has no Michigan rules.
- **North Carolina statutes.** Every ncleg.gov path (G.S. 105-153.3 to 105-153.8 in HTML and PDF, S.L. 2023-134, S.L. 2026-31, S.L. 2026-41 and its bill summary) returned a 403 challenge, to curl and to the fetch tool. The NC rules rest on DOR publications.
- **New Jersey statutes.** pub.njleg.gov, lis.njleg.state.nj.us and njleg.gov refused connections. The NJ rules rest on Division of Taxation publications.
- **Illinois statutes.** ilga.gov still refused connections (35 ILCS 5/201, 203, 204, and the Illinois Administrative Code).
- **New Hampshire.** revenue.nh.gov, nh.gov and gencourt.state.nh.us returned 403 or refused the connection, to curl and to the fetch tool.
- **Georgia.** O.C.G.A. §48-7-27(a)(5)(D) (when the age is measured) and the Social Security paragraph were not found in any enacted bill read. The Code's free online copy is hosted by a commercial publisher for the State and was not used. The legislature's search API needs a site token (401). The Office of Planning and Budget's 1 December 2026 determination (§17.10) was not found on opb.georgia.gov.
- **Virginia.** The Acts of Assembly texts for 2026 c. 7 and 2026 Sp. Sess. I c. 1 were not read; their effect is taken from the codified §58.1-322.03 [S132] and the Department's summary [S138].
- **Not yet published on 2026-12-03:** the 2026 IT-511 (GA), D-401 (NC), NJ-1040, Form 760 (VA) and IT-201-I (NY). The figures for 2026 come from statutes, enacted bills, withholding publications and Department pages, as each subsection says.

---

## 1. The tax year, ages and dates

### 1.1 The tax year
The individual income tax is computed for a taxable year; the rate tables and figures in [S1] and [S2] apply to "taxable years beginning in" 2026 and 2027. Every individual the pack models is assumed to be a calendar-year taxpayer (the usual case; a fiscal-year individual is not modelled). RMDs are counted by **calendar year** too ("distribution calendar year") [S23 (a)(2)].

**Model at 1.0.** `Jurisdiction::fiscal_year()` returns month 1. `tax_year_label(2026)` is "2026". A period is a calendar year, so per-year accumulators keyed by `PeriodCtx::tax_year` line up with both the tax year and the RMD year. Pack state: none.

### 1.2 Ages the rules turn on †
| Age | Rule as written | Source |
|---|---|---|
| 65 (standard deduction addition, senior deduction) | "has attained age 65 before the close of the taxable year"; the IRS treats a person as reaching 65 **on the day before** their 65th birthday, so someone born on 1 January reaches 65 on 31 December of the year before. The IRS states the result as "born before January 2, 1961" for 2025 and "born before January 2, 1962" for 2026 | [S7 §63(f)(1); S8 (C)(ii); S26 "Spouse 65 or Older"; S27; S29 lines 42a–42b] |
| 65 for a spouse who died during the year | the spouse counts as 65 only if 65 **at the time of death** | [S26; S28 Schedule 1-A Part V example] |
| 59½ (10% additional tax; Roth qualified distribution) | "attains age 59½". No source read says how the half year is counted from a date of birth | [S12 §72(t)(2)(A)(i); S17 §408A(d)(2)(A)(i)] |
| 59½ for a governmental 457(b) (the plan may pay) | "the calendar year in which the participant attains age … 59½" (a calendar-year test) | [S18 §457(d)(1)(A)(i)] |
| 55 (Rule of 55) | separation from service "in or after the year you reached age 55" (calendar year) | [S12 §72(t)(2)(A)(v); S31 "Separation from service"] |
| Applicable age for RMDs | the **calendar year** in which the person attains the age (§5.1) | [S22 (b)(1)] |
| RMD divisor | the person's age "as of the employee's birthday in the relevant distribution calendar year" | [S23 (c)(1)] |

**Model at 1.0.** The engine steps in months and stores the full date of birth (docs/07 §5.1). The 65 rules and the RMD rules are year-level and need no month convention. Only 59½ and the Rule of 55's age (which the IRS reads as a calendar-year test) bear on a month. For 59½ the pack must choose a convention; the convention (decided, §9 Q5) is the first month that begins on or after the date six calendar months after the 59th birthday, so access never opens early.

### 1.3 Periods and the dates access turns on
**Ruling for both packs (lead, 2026-12-03, from the UK review).** A period's access is `Open` only if it is open for the whole period, so it is decided from the period's first month. An opening or a closure takes effect from the first period that starts on or after its date. This errs toward later access, never earlier. Milestones stay day-level facts: they give the month the rule turns on (§18), and access follows from the next period that starts on or after it.

**Model at 1.0.** With calendar-year periods, 59½ (§1.2) and the Rule of 55's month after retirement (§4.3) count from 1 January of the year after the date, unless the date is itself in January. The lag is listed in §10.

---

## 2. Filing status †

### 2.1 The statuses the pack offers
- **Married filing jointly (MFJ).** A husband and wife may make a single joint return [S9 §6013(a)]. Their incomes, deductions and the joint rate table (§3.2) apply to the couple together.
- **Single** ("unmarried individuals other than surviving spouses and heads of households") [S1 Table 3; S2 Table 3].
- **Not offered at 1.0:** married filing separately, head of household, and qualifying surviving spouse (§2.3). docs/07 §15.3 already lists "filing statuses other than single and married filing jointly" as a limitation. Their 2026 and 2027 tables are in [S1] and [S2] if a later version adds them.

### 2.2 The year a spouse dies
- **Marital status** is determined at the close of the year, except that if a spouse dies during the year it is determined **as of the time of death** [S10 §7703(a)(1)]. So the survivor is married for the whole year of death [S26 "Spouse died during the year"].
- **A joint return for the year of death** may be made for both spouses, even though the deceased's taxable year ends earlier because of the death [S9 §6013(a)(2)], unless the survivor remarries before the end of that year [S9 §6013(a)(2); S26]. Who signs it (the executor, or the survivor where none is appointed) is in [S9 §6013(a)(3)] and does not change the tax.
- **The year of death is the last year** the survivor can file jointly with the deceased [S26 "Qualifying Surviving Spouse"].
- **Deductions in the year of death.** The decedent's standard deduction is what it would have been had they lived, except that the addition for age applies only if they were 65 or older at death [S26 "Decedent's final return", "Death of spouse"]. The same test applies to the senior deduction [S28 Schedule 1-A Part V example].

### 2.3 After the year of death: single, or qualifying surviving spouse
- **Qualifying surviving spouse (QSS)**, which uses the joint table and the joint standard deduction [S1 Table 1 and §4.14; S26], is available for the **two** tax years after the year of death, but only to a survivor who (a) could have filed jointly for the year of death, (b) has not remarried, and (c) maintains a home that is the main home of a **dependent son, stepson, daughter or stepdaughter**¹, paying over half its cost [S6 §2(a)(1)–(2); S26 "Eligibility rules"].
- Because condition (c) needs a dependent child, and dependants have no tax effect at 1.0 (docs/07 §5.8, §15.3), the pack can't test it. **At 1.0 the survivor files single from the tax year after the year of death.** For a survivor who would qualify, this overstates tax for two years. Listed in §10. The lead decided this, with no scenario fact for a dependent child at 1.0 (§9 Q6).

¹ "Dependent" is the plain word. S26's third test is a child the person can claim as a dependent, or could claim as one except that the child had gross income of $5,200 or more, filed a joint return, or the person could be claimed as a dependent; foster children are excluded [S26 "Eligibility rules", test 3; §9 Q35]. The conclusion that the pack can't test it holds either way.

**Model at 1.0.** Scenario field (docs/07 §5.6): filing status, `Single` or `MarriedFilingJointly`, validated against the household (MFJ needs two people; §19 q10 on two unmarried people is still open, and two single returns is the natural reading). `tax` reads the status from pack state. `on_death` returns, in `SurvivorChanges::effects`, a change of status to `Single` (`SurvivorChanges` has no status field; the trait's doc comment says `on_death` decides "any change of filing status", and pack state is where it lives). `on_death` runs at the end of the period of death and its changes apply from the next period [juris.rs `on_death`], and the core keeps the deceased in `PeriodCtx::alive` for the period of death (`sim/period.rs`: alive means death on or after the period start). So the period of death is taxed jointly on both people's income, as the law requires. Pack state: `filing_status`.

---

## 3. Federal income tax

### 3.1 Income kinds, and how they map to `Character`
| Kind in law | `Character` (docs/07 §6.2) | Taxed as |
|---|---|---|
| Wages; pension and annuity payments; taxable retirement-account distributions; interest; rents; other ordinary income | `Earnings`, `DefinedBenefit`, `Annuity`, `PensionTaxable`, `Interest`, `Rental`, `Other(..)` | ordinary income, rate schedules (§3.2) |
| Qualified dividends | `Dividends` | part of "adjusted net capital gain" [S5 §1(h)(3)(B)], preferential rates (§3.5) |
| Dividends that are not qualified | not modelled at 1.0: every dividend is qualified (§9 Q11, §10) | |
| Long-term capital gain (asset held more than one year [S21 §1222(3)]) | `RealisedGain`; `PropertyGain` (§13) | preferential rates (§3.5) |
| Social Security benefits | `StatePension` | partly taxable by the provisional-income rule (§12.7); the taxable part is ordinary income |
| Tax-free withdrawals (qualified Roth and HSA), gifts and inheritances | `TaxFree`, `PensionTaxFree`, `Windfall` | not income |

Short-term gains (assets held one year or less) are ordinary income; the model treats every `RealisedGain` as long-term (§10).

### 3.2 Rate schedules, 2026 and 2027 †
Tax on taxable income *x* is the base amount for the band plus the rate on the excess over its lower limit. **Married filing jointly** (the same table applies to a surviving spouse under §2(a)) [S1 §4.01 Table 1; S2 §3.01 Table 1]:

| Rate | 2026: over | 2026: base tax | 2027: over | 2027: base tax |
|---|---|---|---|---|
| 10% | $0 | $0 | $0 | $0 |
| 12% | $24,800 | $2,480 | $25,600 | $2,560.00 |
| 22% | $100,800 | $11,600 | $104,050 | $11,974.00 |
| 24% | $211,400 | $35,932 | $218,250 | $37,098.00 |
| 32% | $403,550 | $82,048 | $416,650 | $84,714.00 |
| 35% | $512,450 | $116,896 | $529,100 | $120,698.00 |
| 37% | $768,700 | $206,583.50 | $793,650 | $213,290.50 |

**Single** [S1 §4.01 Table 3; S2 §3.01 Table 3]:

| Rate | 2026: over | 2026: base tax | 2027: over | 2027: base tax |
|---|---|---|---|---|
| 10% | $0 | $0 | $0 | $0 |
| 12% | $12,400 | $1,240 | $12,800 | $1,280.00 |
| 22% | $50,400 | $5,800 | $52,025 | $5,987.00 |
| 24% | $105,700 | $17,966 | $109,125 | $18,549.00 |
| 32% | $201,775 | $41,024 | $208,325 | $42,357.00 |
| 35% | $256,225 | $58,448 | $264,550 | $60,349.00 |
| 37% | $640,600 | $192,979.25 | $661,375 | $199,237.75 |

- The base amounts are what the lower bands produce; each was checked by the spec author against the band limits and rates (for example 2026 joint: $11,600 + 22% × ($211,400 − $100,800) = $35,932). The Verifier should repeat the check.
- **The seven rates are permanent law.** Public Law 119-21 §70101 amended §1(j) to make the tables in force for 2018–2025 permanent [S1 §2.01; S5 §1(j)(1), credits]. So there is no scheduled reversion.
- **2027 is a published year.** IR-2026-133 of 5 November 2026 announced Rev. Proc. 2026-35 [S3], and IRB 2026-48 prints it [S4]. The irs.gov PDF of the revenue procedure still has the placeholder "[Release Date, 2026]" in §1 [S2]; the news release gives the same 2027 figures for the brackets [S3]. See §9 Q4: 2027 becomes a built-in year once the Verifier has read the 2027 tables in the IRB 2026-48 text itself, and until then 2026 is the latest built-in year.

### 3.3 Indexing, rounding, and the Tax Table †
- **How the IRS indexes the brackets.** Each year's tables are the statutory tables in §1(j)(2) with the minimum and maximum of each band increased by a cost-of-living adjustment based on the chained CPI (C-CPI-U) for the twelve months to 31 August of the preceding year [S5 §1(f)(2)(A), (f)(3), (f)(6), (j)(3)(B)]. The base year is 2016, except that for the end of every band above 12% and the start of every band above 22% it is 2017 [S5 §1(j)(3)(B)(i)]. Each increase is rounded **down** to a multiple of **$50**; for single filers (unmarried, not a surviving spouse or head of household) the multiple is **$25** [S5 §1(f)(7), (j)(3)(B)(ii)].
- **What the model does past 2027.** It indexes each figure from the last known year by the scenario's price level and rounds down to that figure's step (docs/07 §6.4): $50 for joint figures, $25 for single bracket limits. This is close to, not the same as, the statute, which indexes from a fixed base year each time; a Verifier comparing an indexed year with a later IRS table should expect small differences.
- **The Tax Table.** A return with taxable income under $100,000 takes its tax from the Tax Table, and the worksheet in §3.5 does the same for its ordinary part [S28 line 16; QDCG worksheet lines 22 and 24]. From $3,000 of taxable income up, the Table gives one amount for each $50 band (for example joint taxable income of $25,300 to $25,350 gives $2,562 for 2025 [S28 p. 68]), so a filed return can differ from the rate schedule by a few dollars. **The model uses the rate schedule for every income** (as the Tax Computation Worksheet does at $100,000 and above). A Verifier must compute expected values from the schedule, not read them from the Tax Table.

### 3.4 The standard deduction and the addition for age †
| Figure | 2026 | 2027 | Source |
|---|---|---|---|
| Basic standard deduction, joint (and surviving spouse) | $32,200 | $33,200 | [S1 §4.14(1); S2 §3.15(1)] |
| Basic standard deduction, single | $16,100 | $16,600 | same |
| Additional amount for age (or blindness), each, if married or a surviving spouse | $1,650 | $1,700 | [S1 §4.14(3); S2 §3.15(3)] |
| Additional amount, if unmarried and not a surviving spouse | $2,050 | $2,100 | same |

- **The rule.** The standard deduction is the basic standard deduction plus the additional standard deduction [S7 §63(c)(1)]. The joint amount is 200% of the single amount [S7 §63(c)(2)(A)]; the single amount is $15,750 from 2025, indexed after 2025 with the increase rounded down to a multiple of $50 [S7 §63(c)(7)]. The additional amount is due for the taxpayer if they have attained 65 before the close of the year, and on a joint return for the spouse on the same test; the statutory base is $600, or $750 for someone not married and not a surviving spouse [S7 §63(f)(1), (f)(3)], indexed [S7 §63(c)(4)] with increases rounded down to $50 [S5 §1(f)(7)(A)].
- **Who counts.** On a joint return, one addition for each spouse who is 65 (§1.2). A single filer has one at most. A deceased spouse counts only if 65 at death (§2.2).
- **Blindness** gives the same addition [S7 §63(f)(2)]. Not modelled (§10).
- **Itemised deductions** are not modelled: the pack always takes the standard deduction (docs/07 §5.7 says the US pack doesn't model itemised deductions).

**Model at 1.0.** `tax`. Figures per year: basic (joint, single), additional (married, unmarried). Indexed, step $50. Pack state: none (ages come from the dates of birth read in `prepare`).

### 3.5 Long-term gains and qualified dividends: how they stack †
**The statute.** If a taxpayer has net capital gain, the tax is capped by §1(h)(1), which taxes the ordinary part at the ordinary rates and the "adjusted net capital gain" (net capital gain plus qualified dividends, less 28%-rate and unrecaptured §1250 gain [S5 §1(h)(3)]) at 0%, 15% and 20% according to where it falls against two limits [S5 §1(h)(1)(A)–(D)]. Since 2018 the limits are the "maximum zero rate amount" and the "maximum 15-percent rate amount" [S5 §1(j)(5)(A)–(B)], indexed from 2017 with increases rounded down to $50 [S5 §1(j)(5)(C)]. The single limit for the zero rate is half the joint one [S5 §1(j)(5)(B)(i)(III)].

| Limit | 2026 joint | 2026 single | 2027 joint | 2027 single |
|---|---|---|---|---|
| Maximum zero rate amount (*Z*) | $98,900 | $49,450 | $102,100 | $51,050 |
| Maximum 15% rate amount (*F*) | $613,700 | $545,500 | $633,600 | $563,200 |

[S1 §4.03; S2 §3.03.] (The "All Other Individuals" row is the single row.)

**For a Verifier: the worksheet, step by step.** The IRS's Qualified Dividends and Capital Gain Tax Worksheet [S28 p. 38] implements §1(h) for a return with no 28%-rate or §1250 gain (the model has none). With *TI* = taxable income, *QD* = qualified dividends, *G* = net long-term capital gain (zero if not positive), *T*(·) = tax on an amount by the ordinary schedule (§3.2):

1. *P* = *QD* + *G* (line 4).
2. *O* = max(0, *TI* − *P*): the ordinary part (line 5).
3. *A* = min(*TI*, *P*): the preferential part actually inside taxable income (line 10).
4. Zero-rate part: *z* = min(*TI*, *Z*) − min(*O*, min(*TI*, *Z*)) (lines 7–9).
5. 15% part: *f* = min(*A* − *z*, max(0, min(*TI*, *F*) − (*O* + *z*))) (lines 11–17).
6. 20% part: *t* = *A* − *z* − *f* (lines 19–20).
7. Tax = min( *T*(*O*) + 0.15*f* + 0.20*t*, *T*(*TI*) ) (lines 18 and 21–25).

So the preferential income sits **on top of** ordinary income: it is taxed at 0% only on the part that fits below *Z* after ordinary income has filled the space, then at 15% up to *F*, then at 20%. Step 7's minimum means the worksheet never charges more than the ordinary schedule would.

**Consequences the model must reproduce.**
- One more dollar of ordinary income (a Roth conversion, an IRA withdrawal) can push a dollar of gain from 0% to 15%, or from 15% to 20%, so the marginal rate on `PensionTaxable` income can be the ordinary rate plus 15 (or 5) points. `margins` must come from the finite difference of the whole computation, not from the ordinary bracket alone (docs/07 §6.2).
- *Z* does not equal the top of the 12% band (2026 joint: $98,900 against $100,800 [S1]). A target "top of the 12% bracket" and a target "top of the 0% gains band" are different targets (§7 case 9).
- Capital losses (a negative `RealisedGain`, allowed by seam change C9) are set against gains; an excess loss is limited and carried forward by §1211(b) and §1212(b) (§13.1). With a net loss, *A* = 0.

### 3.6 The temporary deduction for seniors †
**Law, for 2025 to 2028.** Public Law 119-21 §70103 added a deduction for taxable years beginning before 1 January 2029 [S8 §151(d)(5)(C)(i)], effective for taxable years beginning after 31 December 2024 [S8, note to §70103(c)].
- **Amount.** $6,000 for each **qualified individual**: the taxpayer if they have attained 65 before the close of the year, and on a joint return the spouse on the same test [S8 (C)(i)–(ii)].
- **Phase-out.** Each $6,000 is reduced (not below zero) by **6%** of modified AGI above **$75,000**, or **$150,000** on a joint return [S8 (C)(iii)(I)]. Schedule 1-A works it once and enters the same reduced amount for each qualified spouse, so on a joint return with two qualified people the total falls by 12% of the excess [S29 lines 37–43]. It is gone at $175,000 single and $250,000 joint.
- **Modified AGI** is AGI plus three exclusions that the model never has: income excluded for Puerto Rico, the exclusions claimed on Form 2555, and American Samoa income (Form 4563) [S8 (C)(iii)(II); S29 Part I, line 2e], so for the model MAGI = AGI (§9 Q35). AGI includes the taxable part of Social Security (§12.7).
- **Conditions.** A valid Social Security number for each qualified individual [S8 (C)(iv)]; and a married taxpayer must file jointly [S8 (C)(v)]. The model assumes every person has one, and only offers single and joint (§2.1).
- **It is not part of the standard deduction.** It is a separate deduction in arriving at taxable income for a non-itemiser [S7 §63(b)(2) "the deduction for personal exemptions provided in section 151"], available whether or not the person itemises [S27 tip], and it adds to the age-65 addition [S27].
- **Not indexed.** The $6,000, $75,000 and $150,000 are fixed in the statute [S8], and Rev. Proc. 2026-35 doesn't list it [S2; S3 says only that its personal-exemption figure "does not include the senior deduction"].
- **Dates of birth.** The IRS states eligibility for 2026 as "born before January 2, 1962" [S29 lines 42a–42b], which is §1.2's rule.
- **Year of death.** A spouse who died in the year qualifies only if 65 at death [S28, Schedule 1-A Part V example].

**Decided: model it** (§9 Q2). It is law for three of the plan years that matter most to a user retiring now, it is a few lines in `tax`, and in its phase-out each extra dollar of MAGI removes 6 cents of deduction per qualified person, so the marginal rate is the bracket rate × 1.06 (one qualified person) or × 1.12 (two), for example 22% × 1.12 = 24.64% between $150,000 and $250,000 of joint MAGI. A bracket-filling conversion needs to see that. A `ScheduledChange { from_tax_year: 2029, figure: senior_deduction, value: 0 }` ends it, citing [S8].

### 3.7 The net investment income tax (NIIT) †
**Law, permanent.** An individual owes, in addition to income tax, **3.8%** of the lesser of (a) net investment income, and (b) modified AGI over the threshold [S11 §1411(a)(1)].
- **Threshold:** **$250,000** for a joint return or a surviving spouse; **$200,000** for any other individual other than married filing separately ($125,000) [S11 §1411(b); S30]. **Not indexed:** §1411 contains no adjustment [S11].
- **Net investment income** is interest, dividends, annuities, royalties and rents (outside an active trade or business), and net gain from disposing of property, less allocable deductions [S11 §1411(c)(1)]. It **excludes any distribution** from a plan or arrangement under §401(a), §403(a), §403(b), §408, §408A or §457(b) [S11 §1411(c)(5)], so 401(k), 403(b), 457(b) and IRA withdrawals and Roth conversions are not investment income, though they raise MAGI.
- **MAGI** is AGI plus a foreign-exclusion adjustment the model never has [S11 §1411(d)].

**Mapping.** NII = `Interest` + `Dividends` (all) + `RealisedGain` + the taxable part of `PropertyGain` (§13.2) + `Rental`. Not NII: `Earnings`, `DefinedBenefit`, `PensionTaxable`, `StatePension`, and `Annuity` (at 1.0 an annuity comes only from a pre-tax account, docs/07 §7.11, so it is a plan distribution). Rental is assumed passive (§10). A net capital loss reduces NII by as much as §1211(b) allows against other income, $3,000 (§13.1), the same amount AGI takes: the net gain "may not be less than zero", but losses allowable under §1211(b) may offset it [S143 §1.1411-4(d)(2)], and the regulation's Example 1 reduces NII by "the $3,000 of the excess of capital losses over capital gains" [S143 §1.1411-4(d)(3)(ii)]. Form 8960 line 5a likewise takes the net gain or loss from Form 1040 line 7a [S144 line 5a]. So *G* counts in NII as max(*G*, −$3,000).

**Decided: model it** (§9 Q3). It is short, its thresholds are fixed, and a retiree with a large taxable account crosses it. Its marginal effect on `PensionTaxable` income is +3.8 points whenever 0 < MAGI − threshold < NII, because a pension withdrawal raises MAGI though it is not NII.

### 3.8 Computing the tax: the order of operations for a Verifier
For one tax year *y*, after the period's streams, withdrawals and conversions are settled. For a joint return, add both people's amounts; for single, one person's.

1. **Ordinary income** *OI* = `Earnings` less pre-tax deferrals, deductible IRA and HSA contributions (§11.7) + `DefinedBenefit` + `Annuity` + `PensionTaxable` + `Interest` + `Rental` + `Other(..)`.
2. **Preferential income**: *QD* = `Dividends` (all: every dividend is qualified, §9 Q11); *G* = `RealisedGain` + taxable `PropertyGain` (after the §121 exclusion, §13.2), netted, plus any loss carried forward (§13.1).
3. **Taxable Social Security** *S* from `StatePension` by the provisional-income rule (§12.7), with *M* = *OI* + *QD* + max(*G*, −$3,000).
4. **AGI** = *OI* + *S* + *QD* + max(*G*, −$3,000) (§13.1; −$1,500 is for separate returns, not modelled). **MAGI** = AGI (no tax-exempt interest or foreign income is modelled).
5. **Standard deduction** *SD* = basic(status) + (number of 65+ people on the return) × additional(status) (§3.4).
6. **Senior deduction** *SR* = (number of qualified individuals) × max(0, $6,000 − 0.06 × max(0, MAGI − $75,000 or $150,000)) for *y* ≤ 2028; zero from 2029 (§3.6).
7. **Taxable income** *TI* = max(0, AGI − *SD* − *SR*). (Flooring at zero is the model's convention; the worksheet's own lines floor its intermediate amounts the same way [S28].)
8. **Regular tax** by the §3.5 worksheet, with the §3.2 schedule for the status and year.
9. **NIIT** = 0.038 × min(NII, max(0, MAGI − threshold)) (§3.7), with NII = max(0, `Interest` + `Rental` + *QD* + max(*G*, −$3,000)): a net capital loss reduces NII by the amount step 4 allows [S143 §1.1411-4(d)(2), (d)(3)(ii) Example 1; S144 line 5a].
10. **Total federal tax** = 8 + 9. The 10% (or 20%, 25%) additional taxes on early withdrawals are reported by the core apart from tax (`Access::Penalised`, §4.3). No credits are modelled. State tax is its own line (§17).

**Stub period.** docs/07 §7.7: without year-to-date facts the pack scales the bands, the standard deduction, the senior deduction's thresholds and amounts, the NIIT threshold, and the Social Security base and adjusted base amounts (§12.7) by `PeriodCtx::fraction`, and raises `stub_year_prorated`; with them, it uses the full year's figures with those amounts counted first. US law has no proration; this is a modelling convention. **As built (#109):** the `year_to_date` person fact (income by kind, federal tax paid, required distributions taken, and contributions by kind) is used when everyone in the household gives it: the figures and limits are the whole year's, the income counts with the period's, tax paid comes off the year's tax, the RMD is net of the distributions taken (IRA distributions reduce only the IRAs' requirement, and plan distributions only the plans', §5.2), and contributions are seeded into the year's ledger. If only some people give it, the stub is prorated and the warning names who is missing: it is all or nothing for the household (Orchestrator's ruling on #133). Facts for a plan that starts in January are ignored with `us.year_to_date_ignored`. A refund when more tax was paid than is due is not modelled. Employer contributions to date are not asked for, and neither are SIMPLE IRA or 457(b) contributions (`us.year_to_date_contributions_not_asked`). The pack warns when contributions to date are over a limit or deferrals are over the base limit without a catch-up (`us.year_to_date_over_limit`). The HSA's family limit is checked once for the household. Wages to date count as pay for the IRA limit and the §415(c) room, and for deferrals only up to the deferrals already made, so they make no room for new deferrals in a period with no pay; the HSA's months of coverage count from January.

**Margins.** `marginal_rate` is the finite difference of steps 1–9 for a small rise in `PensionTaxable`; under joint filing both people carry the same margin (`TaxResult::margins`, income.rs). It includes the gains push (§3.5), the senior phase-out (§3.6), NIIT (§3.7) and the Social Security torpedo (§12.7). `next_threshold` is the distance to the next change in that rate, including the points where *Z*, *F*, the phase-out limits and the NIIT threshold bite.

---

## 4. Account kinds, how withdrawals are taxed, and access

### 4.1 The kinds (Appendix B)
Proposed kind ids are a suggestion for the pack issue.

| Kind | Proposed id | `Role` | Withdrawal is | Source |
|---|---|---|---|---|
| Traditional 401(k) / 403(b) | `us.trad_401k` (403(b) a variant or its own kind) | `PreTaxPension` | ordinary income in full, assuming no after-tax basis (`PensionTaxable`) | [S31 "Fully Taxable Payments": amounts withheld on a tax-deferred basis are not cost] |
| Roth 401(k) / 403(b) (designated Roth account) | `us.roth_401k` | `TaxFreeWrapper` | a **qualified distribution** is not income: five-tax-year period **and** 59½, death or disability [S15 §402A(d)(2); S31]. A non-qualified one is taxable in part, by §72 treating the Roth account as a separate contract [S15 §402A(d)(4); S31] (§4.4) | |
| Governmental 457(b) | `us.457b` | `PreTaxPension` | ordinary income when **paid** [S18 §457(a)(1)(A)] | |
| Traditional IRA | `us.trad_ira` | `PreTaxPension` | ordinary income under §72 [S16 §408(d)(1); S32 "Ordinary income"]; fully taxable when there is no basis [S32 "Fully taxable"]. Nondeductible basis and the pro-rata rule (all IRAs as one contract [S16 §408(d)(2)]) are not modelled (§10) | |
| SEP IRA | `us.sep_ira` | `PreTaxPension` | as a traditional IRA; SEPs are IRAs under §408(k) and the IRA RMD rules apply [S25 (a)(4)] | |
| SIMPLE IRA | `us.simple_ira` | `PreTaxPension` | as a traditional IRA, except the additional tax is **25%** in the two years after first participation (§4.3) | [S12 §72(t)(6)] |
| Roth IRA | `us.roth_ira` | `TaxFreeWrapper` | a **qualified distribution** is not income [S17 §408A(d)(1)]: 59½, death or disability (or first home), and not within five taxable years of the first Roth IRA contribution [S17 §408A(d)(2)]. Otherwise ordering rules apply: regular contributions come out first, then conversions (oldest first), then earnings, and only earnings are income [S17 §408A(d)(4)(B)] (§4.4) | |
| HSA | `us.hsa` | `HealthWrapper` | tax-free if used for qualified medical expenses [S19 §223(f)(1)]; otherwise income [S19 §223(f)(2)] plus a **20%** additional tax, except after disability, death, or reaching the Medicare age [S19 §223(f)(4); S33: "reach age 65"] | |
| Taxable brokerage | `us.taxable` | `Taxable` | the gain over cost basis is a long-term gain (`RealisedGain`); the core recovers basis in proportion (`solve.rs` `take`) | [S21 §1222(3)] |
| Savings | `us.savings` | `Cash` | nothing on withdrawal; interest is taxed as it accrues (`characterise_growth` → `Interest`) | |

- **Growth inside a taxable or savings account.** `characterise_growth` returns interest (savings) and dividends (brokerage) as income of the owner each year. How much of a brokerage account's return is dividends, and whether they are qualified, are assumptions on the scenario or account, not law (eelozano kept a dividend yield on its assumptions; the core moved it to pack data).
- **Growth inside every other kind** is not income until withdrawn [S16 §408(d)(1); S18 §457(a)].
- **Annuities bought from a pre-tax account** (docs/07 §7.11) pay ordinary income (`Character::Annuity`), fully taxable with no basis [S31 "Fully Taxable Payments"].

### 4.2 What the HSA rule needs that the model doesn't have
Whether an HSA withdrawal is tax-free depends on what it pays for. The model's spending has no medical tag, so `characterise` can't know. eelozano assumed HSA money pays qualified medical expenses. **Decided at 1.0 (§9 Q9):** the same assumption (withdrawals `TaxFree`, access `Open`), stated on the limitations list. Treating every HSA withdrawal as non-medical (income, +20% before 65) would overstate tax for most users. **⚠ Seam (minor), §8 U2.**

### 4.3 Access: 59½, the 10% additional tax, the Rule of 55, 457(b) †
**The 10% additional tax.** A taxpayer who receives an amount from a **qualified retirement plan** owes an extra **10% of the part of it that is includible in gross income** [S12 §72(t)(1)]. "Qualified retirement plan" here means a §401(a) plan, a §403(a) annuity plan, a §403(b) contract, or an IRA (account or annuity) [S13 §4974(c)].

**Exceptions in scope** [S12 §72(t)(2)(A)]:
- on or after the day the person attains **59½** [(i)];
- to a beneficiary or the estate after the death of the employee [(ii)] (§6.3);
- **Rule of 55:** to an employee after **separation from service after attaining 55** [(v)]. The IRS reads this as separation in or after the **calendar year** in which the person reaches 55, and gives the example of a person who left at 49 and took a distribution in the year they reached 55, who doesn't qualify [S31 "Separation from service"]. It does **not** apply to an IRA [S12 §72(t)(3)(A)], so money rolled to an IRA loses it.
- Other exceptions (disability, substantially equal periodic payments, medical expenses, and the rest of the list) are not modelled (§10). The rule for qualified public safety employees [S12 §72(t)(10); S31] is not modelled.

**457(b).** A governmental 457(b) plan is not a "qualified retirement plan" in §4974(c)'s list [S13], so the 10% additional tax doesn't apply to it, except to amounts rolled into it from a qualified plan or IRA [S12 §72(t)(9)] (not modelled). But **the plan itself may not pay** before the calendar year the participant attains 59½ (governmental plans), severance from employment, or an unforeseeable emergency [S18 §457(d)(1)(A)].

**401(k) in-service limits.** Elective deferrals in a 401(k) may not be distributed before, among others, severance from employment, death, disability, hardship, or, in a profit-sharing or stock bonus plan, 59½ [S14 §401(k)(2)(B)(i)]. These are the events in scope; the statute lists more, such as plan termination (§401(k)(10), not read). Whether a particular plan pays in service is the plan's rule. **At 1.0** (§9 Q8) a 401(k) is `Penalised` while the owner works and is under 59½, as if the plan pays, and this is listed (§10). A governmental 457(b) is `Closed` in that case.

**SIMPLE IRA.** Within two years of first participation in the employer's SIMPLE plan, the rate is **25%** [S12 §72(t)(6)]. The pack has no participation date; proposed: not modelled (§10).

**Model at 1.0.** `access(ctx, acct)`:

| Kind | Before 59½ | From 59½ |
|---|---|---|
| Traditional 401(k)/403(b) | `Penalised { rate: 0.10 }`; `Open` from the period after the owner's retirement if they retire in or after the calendar year they turn 55 (Rule of 55) | `Open` |
| Roth 401(k)/403(b) | see §4.4 (⚠ U1) | `Open` (qualified; five-year period assumed met, §10) |
| Governmental 457(b) | `Closed` while the owner works; `Open` from the period after retirement (severance), with no penalty | `Open` |
| Traditional, SEP, SIMPLE IRA | `Penalised { rate: 0.10 }` (SIMPLE's 25% not modelled) | `Open` |
| Roth IRA | see §4.4 (⚠ U1) | `Open` |
| HSA | `Open` (§4.2) | `Open` |
| Taxable, savings | `Open` | `Open` |

- The owner's retirement month is `PersonPolicy::retirement` in the `Plan`, which the pack reads in `prepare` (`plan.rs` `PlanPerson`). `access` gives one answer per account per period, so "from the period after retirement" means from the first period that starts on or after the month after the retirement month (§1.3). Withdrawals in the rest of the year of retirement are treated as before separation. With yearly periods this understates access in that year only, and never overstates it (§10). The law looks at separation from the employer that sponsors **that** plan; the model has one retirement date per person (§10).
- `Access::Penalised { rate }` is charged by the core on the **gross** withdrawal and reported apart from tax (`solve.rs`: `penalty_rate`; `projection.rs`: "Penalties paid on access before an account opens"). For a fully taxable traditional account the includible part is the whole amount, so this matches §72(t)(1).
- A milestone for 59½ is in Appendix B's list; §18 gives it, and it must agree with this table (docs/07 §6.1).

### 4.4 Roth withdrawals before 59½ †
- **Roth IRA.** Distributions come first from regular contributions (no tax, no additional tax), then from conversions in order, the taxable part of each first, then from earnings [S17 §408A(d)(4)(B)]. Earnings withdrawn before 59½ are income and bear the 10% additional tax, since §72(t)(1) charges it on the part includible in income [S12]. A converted amount withdrawn within five years of its conversion bears the 10% tax as if it were income [S17 §408A(d)(3)(F)] (the "five-year clock", not modelled at 1.0, docs/07 §7.8).
- **Roth 401(k).** A non-qualified distribution is taxed under §72 with the designated Roth account as its own contract [S15 §402A(d)(4)]; the IRS says the general rules of its pension chapter apply [S31]. The pro-rata basis recovery rule those rules use (§72(e)(8)) was not read. The Rule of 55 exception applies to the 10% tax.
- **What this needs.** The contribution basis of each Roth account (a fact the user enters, then pack state), and an additional tax on **part** of a withdrawal. **⚠ Seam: `Access::Penalised { rate }` is a fraction of the gross withdrawal, but §72(t) charges only the includible part, and for a Roth that share changes with the amount withdrawn** (zero until the basis is used up). See §8 U1 for the options. `characterise` can already split a Roth withdrawal into `TaxFree` (basis) and `PensionTaxable` (earnings) from the tracked basis; only the 10% on the earnings part has no way through `access`.

---

## 5. Required minimum distributions and Roth conversions

### 5.1 Who must take them, and from when †
**Applicable age by date of birth** [S14 §401(a)(9)(C)(v); S22 (b)(2)]:

| Born | Applicable age |
|---|---|
| before 1 July 1949 | 70½ |
| 1 July 1949 – 31 December 1950 | 72 |
| 1 January 1951 – 31 December 1958 | 73 |
| **1959** | **73**, with a warning (below) |
| 1 January 1960 or later | 75 |

- **Born in 1959 †.** The statute says the applicable age is 73 for a person who "attains age 72 after December 31, 2022, and age 73 before January 1, 2033", and 75 for a person who "attains age 74 after December 31, 2032" [S14 §401(a)(9)(C)(v)(I)–(II)]. A person born in 1959 attains 73 in 2032 and 74 in 2033, so both clauses describe them. The final regulation leaves the paragraph for them **"[Reserved]"** [S22 (b)(2)(v)]. No enacted fix was found. **Decided (§9 Q1):** the pack uses **73**, the reading the IRS proposed regulations of July 2024 take. No proposed regulation is in §0, so the Verifier reads its text and adds it as a source; if it is not 73 there, this returns to the lead. The pack raises the warning `us.rmd_age_1959_unsettled` on any 1959 birth.
- **Required beginning date (RBD).** For an IRA (including SEP and SIMPLE IRAs): **1 April** of the year after the year the owner attains the applicable age [S25 (b)(1)(i)]. For a 401(k), 403(b) or governmental 457(b): 1 April after the **later** of that year and the year the employee **retires from the employer maintaining the plan**, except that a 5% owner of a non-governmental employer's plan uses the age year only, and a plan may choose the age year for everyone [S14 §401(a)(9)(C)(i); S22 (b)(1), (b)(3)–(4); S31 "Required beginning date"].
- **Kinds with lifetime RMDs:** traditional 401(k)/403(b), governmental 457(b), traditional, SEP and SIMPLE IRAs. **Not** a Roth IRA during the owner's life [S25 (b)(1)(ii)], and **not** a designated Roth account (Roth 401(k)) before death [S15 §402A(d)(5)]; its balance is left out of the plan's RMD base [S23 (b)(3)]. An HSA and taxable accounts have none.

### 5.2 How much †
- **Amount** for a distribution calendar year = the account balance at **31 December of the previous year** ÷ the **applicable denominator** [S23 (a)(1), (b)(1); S25 (b)(2)]. It never exceeds the balance [S23 (a)(1)].
- **Denominator** = the Uniform Lifetime Table entry for the owner's age on their birthday in that year [S23 (c)(1)], unless the sole beneficiary is a spouse **more than 10 years younger**, when the Joint and Last Survivor Table applies [S23 (c)(2)] (not modelled at 1.0: the Uniform Lifetime Table is used for everyone, listed in §10, §9 Q7).
- **Uniform Lifetime Table** [S24 (c), Table 2], applicable denominator by age:

| Age | Div. | Age | Div. | Age | Div. | Age | Div. | Age | Div. |
|---|---|---|---|---|---|---|---|---|---|
| 72 | 27.4 | 82 | 18.5 | 92 | 10.8 | 102 | 5.6 | 112 | 3.3 |
| 73 | 26.5 | 83 | 17.7 | 93 | 10.1 | 103 | 5.2 | 113 | 3.1 |
| 74 | 25.5 | 84 | 16.8 | 94 | 9.5 | 104 | 4.9 | 114 | 3.0 |
| 75 | 24.6 | 85 | 16.0 | 95 | 8.9 | 105 | 4.6 | 115 | 2.9 |
| 76 | 23.7 | 86 | 15.2 | 96 | 8.4 | 106 | 4.3 | 116 | 2.8 |
| 77 | 22.9 | 87 | 14.4 | 97 | 7.8 | 107 | 4.1 | 117 | 2.7 |
| 78 | 22.0 | 88 | 13.7 | 98 | 7.3 | 108 | 3.9 | 118 | 2.5 |
| 79 | 21.1 | 89 | 12.9 | 99 | 6.8 | 109 | 3.7 | 119 | 2.3 |
| 80 | 20.2 | 90 | 12.2 | 100 | 6.4 | 110 | 3.5 | 120+ | 2.0 |
| 81 | 19.4 | 91 | 11.5 | 101 | 6.0 | 111 | 3.4 | | |

  The table applies to distribution years from 1 January 2022 [S24, applicability paragraph]. It is law, not indexed, with no year in it; it is not a `Figures` value.
- **Several IRAs.** The RMD is worked out for each IRA and the total may be taken from any one or more of the owner's own non-Roth IRAs [S25 (e)(1)(i), (e)(2)(i)]. IRAs may not satisfy a 403(b)'s RMD or the reverse [S25 (e)(3)]. Each 401(k) plan's RMD is its own [S23 (b)(1) aggregates only accounts under one plan]. How several 403(b)s combine (26 CFR 1.403(b)-6) was not read.
- **Year of death.** An RMD is due for the calendar year of the owner's death [S23 (c)(1)].
- **Taking more** in one year gives no credit in later years [S23 (a)(6)].
- **Missing one** costs an excise tax of 25% of the shortfall [S13 §4974(a)] (10% if corrected in time [S31]). The model always takes the RMD, so this never arises.
- **Annuity purchase** with part of an account (docs/07 §7.11): after the year of purchase, the remaining balance is distributed under the normal rule [S23 (a)(5)(iii)], and the annuity's own payments satisfy the rule for the contract. In the year of purchase the account's RMD must still be met [S23 (a)(5)(ii)]. So the model's treatment (RMD on the remaining balance, the annuity as its own stream) matches the default rule.

### 5.3 First-year timing †
- **The law.** The RMD for the **first** distribution calendar year may be taken as late as **1 April of the next year**; every other year's must be taken by 31 December [S23 (a)(3)]. A person who waits therefore takes two RMDs in their second year, the second based on the 31 December balance after the first year [S23 (a)(3), (b)(1)].
- **Decided at 1.0 (§9 Q10):** take every RMD in its own calendar year, including the first. The April deferral is not modelled (§10). It is a timing choice that can only move income between two years, and modelling it needs a scenario decision per person.
- **The plan's first period (docs/07 §19 q19, decision 5).** The model takes an RMD in period 0, from the prior year-end balance the user enters (`UsAccountFacts::prior_year_end_balance`), or failing that from the account's observation with the warning `us.rmd_prior_balance_estimated`. This is the right legal answer, because the RMD is due for the year whether or not the plan has a previous period.
- **A stub first period.** The RMD is an annual amount owed by 31 December, not a rate per month; the law has no proration. **Decided (§9 Q12):** the full year's RMD in a stub period, less any distribution year-to-date facts record, not scaled by `fraction`. eelozano prorated by the period's share of a year.

**Model at 1.0.** `required_withdrawals(ctx, accts)`: for each owner alive in the period and each RMD kind, from the first distribution calendar year (the applicable-age year; for a plan account, the later of that and the year of the owner's retirement month, for every plan account, §8 U5, §9 Q13): balance at the previous 31 December ÷ divisor. IRAs per owner as a total, taken pro rata across their IRAs (eelozano's choice; the law lets any IRA pay it); plan accounts each separately. `end_period` records each pre-tax account's closing balance in pack state as the next year's prior balance (seam change C2, `docs/seam-walkthrough.md` case 10). Pack state: `prior_year_end[account]`. The milestone "start of required withdrawals" (Appendix B) is the January of the first distribution calendar year (§18).

### 5.4 Roth conversions †
- **Taxed as ordinary income.** A conversion of a traditional IRA (other than a Roth IRA) to a Roth IRA is treated as a distribution rolled into the Roth IRA: the amount that would have been income is included in gross income, and **§72(t) does not apply** [S17 §408A(d)(3)(A)(i)–(ii), (C)]. The same holds for a rollover from a 401(k), 403(b) or governmental 457(b) to a Roth IRA [S17 §408A(d)(3)(B), referring to eligible retirement plans] and for an **in-plan** rollover to a designated Roth account [S15 §402A(c)(4)(A)], which a plan may allow even for amounts not otherwise distributable [S15 §402A(c)(4)(E)].
- **Not an RMD.** An amount required to be distributed can't be rolled over [S16 §408(d)(3)(E)], so in an RMD year only the excess over the RMD can be converted. The pipeline takes required withdrawals (step 4) before conversions (step 7), which matches.
- **SIMPLE IRA within two years.** A distribution from a SIMPLE IRA to which the 25% rate applies can only be rolled to another SIMPLE IRA [S16 §408(d)(3)(G)], so it can't be converted. With no participation date (§4.3), the pack can't check it (§10).
- **Not modelled at 1.0** (Appendix B, docs/07 §7.8): the five-year clock on converted amounts [S17 §408A(d)(3)(F)] and the pro-rata rule for an IRA owner with after-tax basis [S16 §408(d)(2)].

**Model at 1.0.** `conversions()`: traditional/SEP/SIMPLE IRA → Roth IRA; traditional 401(k)/403(b) → Roth 401(k)/403(b) (in plan) and → Roth IRA; governmental 457(b) → Roth IRA (and in plan, if the plan has a Roth program; the plan may not, §10). `characterise_conversion` returns the amount as `PensionTaxable` of the owner, with no penalty. If the Roth account needs a contribution basis (§4.4), the converted amount is added to it as conversion basis. Appendix E case 9 uses a fill target (§7).

---

## 6. On death: what a surviving spouse inherits †

docs/07 §15.3 lists "inherited retirement accounts" as a limitation for the US, with each pack saying in `on_death` what happens to each of the deceased's accounts and raising a warning for any simplification. Part 1 assumes the surviving spouse is the **sole beneficiary** of every account the deceased owned (beneficiary designations are not modelled, §10).

### 6.1 The survivor's choices in law
- **IRAs (traditional, SEP, SIMPLE, Roth).** A surviving spouse who is the sole beneficiary with an unlimited right to withdraw may **treat the IRA as their own**, by redesignating it or by rolling it into their own IRA; they are deemed to elect it if they contribute to it or miss a beneficiary RMD [S25 (c)(1)–(2); S32 "Inherited from spouse"]. After the election the spouse is the owner **for all purposes, including §72(t)** [S25 (c)(3)]. Or they may remain a **beneficiary** [S32 option 3], in which case distributions are "made to a beneficiary … on or after the death" and the 10% additional tax doesn't apply [S12 §72(t)(2)(A)(ii)].
- **Roth IRA.** The same election; as owner the spouse has no lifetime RMD [S25 (b)(1)(ii)]. A spouse who stays a beneficiary may delay RMDs until the owner would have reached the applicable age [S25 (b)(1)(ii)].
- **401(k), 403(b), governmental 457(b).** The IRS lists rolling over to the spouse's own IRA among the spouse's choices for IRAs [S32]; for employer plans the spousal rollover section (§402(c)(9)) was not read. A spouse who stays in the plan may elect to be treated as the employee for RMD purposes, with distributions starting no earlier than when the employee would have reached the applicable age [S14 §401(a)(9)(B)(iv)].
- **HSA.** If the spouse is the designated beneficiary, the HSA is treated as the spouse's own [S19 §223(f)(8)(A); S33].
- **Taxable account.** For the deceased's share, the survivor's basis is the **fair market value at the date of death** [S20 §1014(a)(1)]. For an asset held jointly, only the deceased's share is stepped up (§1014(b)(9), not read; §9 Q25, Q36).
- **Cash.** Passes with no tax.
- **The year of death.** The deceased's RMD for that year is still due [S23 (c)(1)]; if the spouse elects in the year of death, they take the deceased's remaining RMD for that year, not one of their own [S25 (c)(3)].

### 6.2 Model at 1.0
`on_death(ctx, who, accts) -> SurvivorChanges` (juris.rs), run at the end of the period of death, changes from the next period:

| Deceased's account | `Succession` | Note |
|---|---|---|
| Traditional, SEP or SIMPLE IRA | `Retitle { owner: survivor, kind: us.trad_ira, cost_basis: None }` | spouse treats as own |
| Roth IRA | `Retitle { owner: survivor, kind: us.roth_ira }`, contribution basis carried | treat as own |
| Traditional 401(k)/403(b), governmental 457(b) | `Retitle { owner: survivor, kind: us.trad_ira }` | rollover to own IRA; the Rule of 55 and the 457(b) exemption are lost with it (§6.3) |
| Roth 401(k)/403(b) | `Retitle { owner: survivor, kind: us.roth_ira }` | rollover to Roth IRA |
| HSA | `Retitle { owner: survivor, kind: us.hsa }` | [S19 §223(f)(8)(A)] |
| Taxable | `Retitle { owner: survivor, kind: us.taxable, cost_basis: Some(closing balance) }` | basis of the deceased's share stepped up to value at death (seam change C8; §6.1) |
| Savings | `MoveInto(survivor's savings)` or `Retitle` | no tax |

Effects: filing status becomes `Single` from the next tax year (§2.3); `prior_year_end` for each retitled pre-tax account is that account's closing balance, so the survivor's RMD next year uses it with the survivor's own age and divisor (§5.2). The deceased's RMD for the year of death was already taken in that period (step 4 runs while the deceased is in `ctx.alive`). Pack state: as §2 and §5.

### 6.3 The simplification, and its warning
Treating every account as the survivor's own is the IRS's usual case, and is exact for a survivor aged 59½ or more. For a **survivor under 59½** it is not the best choice in law: as a beneficiary they could withdraw with no 10% additional tax [S12 §72(t)(2)(A)(ii)], and a 457(b) or a 401(k) left in the plan keeps its own access rules. **Decided (§9 Q16):** at 1.0 retitle as above and raise `us.inherited_as_own_under_59_half` naming the account, so the user knows the result overstates the additional tax; an inherited-account kind (penalty-free, beneficiary RMDs) is first on the US inherited-accounts list after 1.0.

---

## 11. Contributions: limits, catch-ups, the employer's share and `FederalMaximum`

All limits are per **person** and per **calendar year** (the tax year, §1.1). Figures for 2026 come from Notice 2025-67 [S34] and Rev. Proc. 2025-19 [S36]. Figures for 2027 come from Notice 2026-66 [S35] and Rev. Proc. 2026-24 [S37]. The rules come from the Code sections cited.

### 11.1 Elective deferrals: 401(k), 403(b) and governmental 457(b) †

| Limit | 2026 | 2027 | Source |
|---|---|---|---|
| Elective deferrals, all of the person's 401(k), 403(b) and SIMPLE deferrals together (§402(g)(1)) | $24,500 | $25,500 | [S34; S35; S39 §402(g)(1)(A), (g)(3)(D)] |
| Governmental 457(b) deferrals (§457(e)(15)) | $24,500 | $25,500 | [S34; S35; S45 §457(b)(2), (c)] |
| Catch-up for a person aged 50 or over (§414(v)(2)(B)(i)) | $8,000 | $8,500 | [S34; S35] |
| Catch-up for a person who reaches 60, 61, 62 or 63 in the year (§414(v)(2)(E)(i)), in place of the 50+ amount | $11,250 | $11,750 | [S34; S35; S40 §414(v)(2)(B)(i), (E)(i)] |
| Roth catch-up wage threshold: wages for the **previous** year from the employer that sponsors the plan | $150,000 (2025 wages) | $155,000 (2026 wages) | [S34; S35; S40 §414(v)(7)] |
| Compensation that a plan may count (§401(a)(17)) | $360,000 | $375,000 | [S34; S35] |

- **One limit across all employers †.** §402(g) limits "the elective deferrals of any individual for any taxable year" [S39 §402(g)(1)(A)]. Pre-tax and designated Roth deferrals share it, and so do SIMPLE IRA deferrals, which §402(g)(3)(D) lists as elective deferrals [S39]. A person with two jobs has one $24,500 limit for 2026, not two.
- **457(b) is separate †.** §457(c) caps what one person defers under 457(b) at the §457(b)(2) amount [S45]. Nothing read counts 401(k) or 403(b) deferrals against that cap. So a person with a 403(b) and a governmental 457(b) can defer up to both limits. This is easy to get wrong. **Decided (§9 Q20):** the two limits are separate. The Verifier confirms from §457 and §402(g) that no coordination rule was missed.
- **Who gets a catch-up †.** The test is the year, not the birthday. An "eligible participant" is one "who would attain age 50 by the end of the taxable year" [S40 §414(v)(5)]. The higher amount applies to someone who reaches 60 but not 64 by the end of the year [S40 §414(v)(2)(B)(i)]. Notice 2025-67 says "who attain age 60, 61, 62, or 63 in 2026" [S34]. So the catch-up is available for the whole calendar year in which the person turns 50, from January.
- **Catch-ups are limited by pay.** A catch-up is the lesser of the dollar amount and the person's compensation less their other elective deferrals [S40 §414(v)(2)(A)].
- **A catch-up applies only once the ordinary limit is reached.** §414(v)(5)(B) adds a second test for eligibility: no other elective deferrals can be made because of a limit [S40 §414(v)(5)(B)]. So the pack allows the catch-up part of a request only after the ordinary limit is used up (§9 Q37).
- **Catch-ups sit outside 415(c).** They are not counted against §415(c) [S40 §414(v)(3)(A)] (§11.2).
- **The 457(b) special catch-up.** In the last three years before the plan's normal retirement age, a 457(b) may allow a higher amount [S45 §457(b)(3)]. A person using it gets no §414(v) catch-up in that plan [S40 §414(v)(6)(C)]. Not modelled (§10).

**The Roth catch-up rule from 2026 †**
- **The law.** If a participant's wages (§3121(a)) for the **preceding** calendar year **from the employer sponsoring the plan** exceeded the threshold, their catch-up contributions must be designated Roth contributions [S40 §414(v)(7)(A)]. The threshold was $145,000, is indexed, and rounds down to a multiple of $5,000 [S40 §414(v)(7)(E)]. For 2026 it is $150,000, applied to 2025 wages [S34]; for 2027 it is $155,000, applied to 2026 wages [S35].
- **Which plans.** The rule covers 401(k), 403(b) and governmental 457(b) plans [S40 §414(v)(6)(A)(i)–(iii), read with (v)(7)(C)]. It does not cover SEPs or SIMPLE IRAs [S40 §414(v)(7)(C); S34: "(other than a plan described in section 408(k) or (p))"].
- **When it applies.** The final regulations were issued 15 September 2025. They "generally apply to contributions in taxable years beginning after Dec. 31, 2026". For 2026, the final regulations "permit plans to implement the Roth catch-up requirement for taxable years beginning before 2027 using a reasonable, good faith interpretation of statutory provisions". They "do not extend or modify the administrative transition period provided under Notice 2023-62, which generally ends on Dec. 31, 2025" [S38]. So the rule binds in 2026, and in 2027 the regulations govern how it binds. Some governmental and collectively bargained plans have later dates [S38]. Those dates were not read and are not modelled.
- **No wages, no rule.** A person with no wages for the previous year from that employer is not covered, because the test reads that employer's wages [S40 §414(v)(7)(A)].

**Model at 1.0**
- **Which hook.** `contribute`.
- **Pack state.** Per person and tax year, the person's elective deferrals so far, split into 402(g) deferrals and 457(b) deferrals. Also the person's `Earnings` for each tax year, recorded by `end_period` from the settled income that C9 passes it. That record is the "previous year's wages".
- **The deferral cap.** For each request on a 401(k), 403(b) or 457(b) account, the employee amount is capped at the remaining room: the limit, plus the catch-up for the person's age in the year, less deferrals already recorded. The catch-up part is allowed only once the ordinary limit is reached (§9 Q37). Anything over the cap is `refused`, with `us.deferral_limit` naming the limit.
- **The pay cap.** The employee amount is also capped at the period's `Earnings` less other deferrals. With no earnings there is no deferral.
- **Roth catch-up.** If the person's recorded `Earnings` for the previous tax year exceed that year's threshold, the catch-up part of a request on a **pre-tax** account is refused, with `us.roth_catch_up_required`, unless the user has a Roth 401(k) contribution to take it. The pack can't move the amount to the Roth account itself (⚠ Seam U8).
- **One-employer approximation.** `Earnings` stands for "wages from the employer sponsoring the plan". This approximation is the same as U5 in part 1.
- **The first period.** In the plan's first period there is no previous year in state. A person fact, "last year's wages from this employer were over the threshold" (yes/no), answers the test for the first year.

### 11.2 The 415(c) limit on annual additions †
- **The limit.** Annual additions to a participant's defined contribution accounts may not exceed the lesser of the dollar amount and **100% of the participant's compensation** [S41 §415(c)(1)]. The dollar amount is **$72,000 for 2026** [S34] and **$75,000 for 2027** [S35].
- **What counts.** Employee deferrals (pre-tax and Roth) and employer contributions count. Catch-ups do not [S40 §414(v)(3)(A)].
- **SEP.** A SEP's employer contribution is capped by the same dollar amount [S39 §402(h)(2)(B)] (§11.3).
- **Model at 1.0.**
  - **Which accounts.** The pack applies 415(c) per person across that person's 401(k), 403(b) and SEP accounts, as if one employer sponsored them all (U5).
  - **Order.** The employee deferral is taken first, within §11.1. The employer amount then fills the remaining 415(c) room. Any employer excess is `refused`, with `us.annual_additions_limit`.
  - **457(b).** Whether a governmental 457(b) counts toward 415(c) was not read. Decided: it does not (§9 Q20); the Verifier confirms from §415.

### 11.3 The employer's share and the match
- **What the core sends.** The core works out the employer amount from the scenario's `EmployerRule` (a fixed share of earnings plus matching tiers). It passes that amount to the pack in `ContributionRequest::employer`.
- **The pay cap.** A plan counts no more pay than §401(a)(17) allows: $360,000 for 2026 and $375,000 for 2027 [S34; S35]. Every rule in `EmployerRule` is a share of earnings, so the pack scales the employer amount by min(1, limit ÷ the person's yearly `Earnings`). That is exact for share-of-pay rules. In a SIMPLE IRA the cap applies only to the 2% non-elective contribution, not to the match [S46 §408(p)(2)(B)(ii)], so only the fixed share is scaled there.
- **Tax.** Employer contributions go to the pre-tax side and are not income when paid in. They are income when withdrawn, as part 1 §4.1 sets out. For a SEP, the employer's contributions are not treated as distributed or as the employee's own contributions within the §402(h)(2) limit [S39 §402(h)(1)–(2)].
- **Roth employer contributions.** These were not read and are not modelled. Every employer contribution lands pre-tax. A request that sends an employer amount to a Roth account is ⚠ Seam U8.
- **SEP limit.** A SEP's employer contribution may not exceed the lesser of **25% of compensation** from that employer and the 415(c) dollar amount [S39 §402(h)(2)]. The pack uses the person's `Earnings` as compensation.
  - **Self-employed people.** For them, compensation is net earnings after deductions that were not read. Using `Earnings` overstates their limit (§10).
- **SIMPLE IRA.** The employer either matches up to the "applicable percentage", **3%**, or makes a 2% non-elective contribution [S46 §408(p)(2)(A)(iii), (B)(i), (C)(ii)(I)]. An employer may elect a lower matching percentage, not below 1% [S46 §408(p)(2)(C)(ii)(II)]. A larger employer that makes the §408(p)(2)(E)(i)(II) election uses 4% for the match and 3% for the non-elective contribution [S46 §408(p)(2)(B)(iii), (C)(ii)(IV)]. The non-elective contribution counts pay only up to the §401(a)(17) limit and only for employees with at least $5,000 of pay [S46]. Which one is a plan fact, so the user sets `EmployerRule` to match. The pack raises `us.simple_employer_above_statute` if the rule exceeds the statutory 3% matched, or 2% fixed. It doesn't model the lower-match election or the larger employer's 4% and 3% election; both are listed in §10 (§9 Q37).
- **Not modelled.** Vesting, true-up matches, and the extra SIMPLE non-elective contribution of $5,300 for 2026 [S34].

### 11.4 IRAs †

| Limit | 2026 | 2027 | Source |
|---|---|---|---|
| IRA contributions, traditional and Roth together | $7,500 | $7,500 | [S34; S35] |
| Catch-up, aged 50 or over by the end of the year | $1,100 | $1,100 | [S34; S35; S42 §219(b)(5)(B)] |
| Deduction phase-out: person is an active participant, single | $81,000–$91,000 | $83,000–$93,000 | [S34; S35] |
| Deduction phase-out: person is an active participant, joint | $129,000–$149,000 | $133,000–$153,000 | [S34; S35] |
| Deduction phase-out: person is not an active participant but their spouse is, joint | $242,000–$252,000 | $250,000–$260,000 | [S34; S35] |
| Roth IRA phase-out, single | $153,000–$168,000 | $158,000–$173,000 | [S34; S35] |
| Roth IRA phase-out, joint | $242,000–$252,000 | $250,000–$260,000 | [S34; S35] |

- **Pay limit.** The limit is also capped at the person's compensation [S42 §219(b)(1)]. A spouse with little or no pay can use the couple's combined compensation on a joint return [S42 §219(c)]. Only the opening of §219(c) was read, so the pack takes the rule as "the couple's combined `Earnings`, less the other spouse's IRA contributions". The Citation Checker should confirm this against the full subsection.
- **Traditional IRA deduction †.** If the person or their spouse is an active participant in an employer plan, the deductible limit falls by limit × (AGI − lower bound) ÷ $10,000 ($20,000 on a joint return) [S42 §219(g)(2)(A)].
  - It is not cut below $200 unless it reaches zero [S42 §219(g)(2)(B)].
  - The **reduction** rounds down to the next lowest multiple of $10, so the reduced limit rounds up [S42 §219(g)(2)(C); S141 Worksheet 1-2 line 4]. For example, single at MAGI $86,123: 7,500 × 5,123 ÷ 10,000 = 3,842.25, which rounds to 3,840, leaving $3,660.
  - The AGI here counts taxable Social Security and ignores the IRA deduction itself [S42 §219(g)(3)(A)], so it isn't circular.
  - **Check.** The published ranges are $10,000 wide for single and $20,000 for joint, except the spouse-of-a-participant range, which is $10,000 [S34]. That fits the statute.
- **Roth IRA †.** The limit falls by limit × (AGI − lower bound) ÷ $15,000 ($10,000 on a joint return) [S43 §408A(c)(3)(A)], with the same $200 floor and the same rounding of the reduction down to $10, which §408A(c)(3)(A) takes from §219(g)(2) [S43 §408A(c)(3)(A); S141 Worksheet 2-2 line 8]. The AGI here leaves out income from a Roth conversion [S43 §408A(c)(3)(B)(i)].
- **Model at 1.0.**
  - **The cap.** `contribute` caps each IRA request at the remaining combined room. Then it applies the phase-out the account's kind is subject to.
  - **No nondeductible basis.** The model holds no nondeductible basis (part 1 §10). So the non-deductible part of a traditional IRA request is refused with `us.ira_not_deductible`, not added as basis.
  - **The Roth excess.** The excess over the Roth limit is refused with `us.roth_ira_income_limit`.
  - **Active participant.** Status belongs to the year [S42 §219(g)(1), (g)(5)]. A year with an employee or employer contribution to the person's §401(a) plan (a 401(k)), 403(b), SEP or SIMPLE account makes them one; a 457(b) doesn't. The person fact `active_participant` covers other years: left empty, they are not one; "yes" makes them one in any year they work, up to their retirement month; "no" never overrides a year with plan money, which wins with the warning `us.active_participant_overridden`. `contribute` and the end-of-year check (`end_period`) use the same test. The statute's full definition [S42 §219(g)(5)] was not read.
  - **Which year's AGI.** The phase-outs turn on the **year's** AGI, but `contribute` runs at step 2, before withdrawals are settled. Decided (§9 Q21): the pack tests against the AGI the period's streams give, then `end_period` raises `us.ira_limit_after_withdrawals` if the settled AGI would have allowed less. The contribution is not unwound (§9 Q21).

### 11.5 SIMPLE IRA

| Limit | 2026 | 2027 | Source |
|---|---|---|---|
| Salary reduction contributions (§408(p)(2)(E)(i)(III)) | $17,000 | $17,500 | [S34; S35] |
| Higher limit for certain plans (§408(p)(2)(E)(i)(I) or (II)) | $18,100 | $19,100 | [S34; S35] |
| Catch-up, 50 or over (§414(v)(2)(B)(ii)) | $4,000 | $4,000 | [S34; S35] |
| Catch-up, reaching 60–63 in the year (§414(v)(2)(E)(ii)) | $5,250 | $5,250 | [S34; S35] |
| Catch-up, 50 or over, certain plans (§414(v)(2)(B)(iii)) | $3,850 | $3,850 | [S34; S35] |

- **Which limit applies.** Whether a plan has the higher limit depends on the employer, which is a plan fact. The pack takes it as pack data on the account, "higher-limit SIMPLE", defaulting to no.
- **Catch-up for higher-limit plans aged 60–63.** The notices give no separate figure for this case [S34; S35]. Decided: the $3,850 applies at every age 50 or over in those plans (§9 Q20); the Verifier confirms from §414(v).
- **The 402(g) limit too.** SIMPLE deferrals also count toward the person's §402(g) limit [S39 §402(g)(3)(D)] (§11.1).
- **No Roth catch-up rule.** It doesn't apply to SIMPLE IRAs (§11.1).

### 11.6 HSA †

| Limit | 2026 | 2027 | Source |
|---|---|---|---|
| Self-only HDHP coverage | $4,400 | $4,500 | [S36 §2.01; S37] |
| Family HDHP coverage | $8,750 | $9,000 | [S36; S37] |
| Additional amount, aged 55 or over by the end of the year (not indexed) | $1,000 | $1,000 | [S44 §223(b)(3)] |
| HDHP minimum deductible, self-only / family | $1,700 / $3,400 | $1,750 / $3,500 | [S36; S37] |
| HDHP out-of-pocket maximum, self-only / family | $8,500 / $17,000 | $8,700 / $17,400 | [S36; S37] |

- **Monthly limits.** The yearly limit is the sum of monthly limits. Each month the person is an eligible individual counts 1/12 of the yearly figure for that month's coverage [S44 §223(b)(1)–(2)].
- **Medicare †.** The limit is **zero** from the first month the person is entitled to Medicare [S44 §223(b)(7)]. Entitlement isn't automatic at 65 for someone who hasn't applied. The pack assumes it begins with the month of the 65th birthday, the same as the HSA access rule in part 1 §4.1. Decided (§9 Q22); the Verifier confirms from §223.
- **Model at 1.0.**
  - **Account facts.** Coverage type (self-only or family) and whether the person has HDHP coverage. The months of coverage follow the contribution's dates.
  - **Spouses with family coverage.** How they divide the family limit (§223(b)(5)) was not read. Decided (§9 Q22), as eelozano does: one family limit per household, plus each spouse's own $1,000 if they are 55 or over. The Verifier confirms from §223(b)(5).
  - **Employer contributions.** HSA contributions an employer makes count against the same limit. That is the usual reading, but the subsection was not read. Decided (§9 Q22); the Verifier confirms from §223.
  - **The HDHP figures.** They are shown on the Figures screen, but the pack doesn't test a plan's deductible.
  - **The last-month rule.** A person who is an eligible individual in the last month of the year is treated as eligible for all twelve months, with a testing period and a 10% additional tax [§223(b)(8), not read]. Not modelled; listed in §10 (§9 Q37).

### 11.7 How contributions change taxable income
Part 1 §3.8 step 1 counts `Earnings` gross. Part 2 adds the following.
- **Pre-tax employee deferrals.** These go to 401(k), 403(b), governmental 457(b) and SIMPLE IRA accounts, and are subtracted from the person's `Earnings`. A deferral within the §402(g) limit is not included in gross income [S39 §402(g)(1)(A), read with §402(e)(3) and (h)(1)(B), which it refers to]. A 457(b) deferral is income only when paid [S18 §457(a)(1)(A)].
- **Designated Roth deferrals and Roth IRA contributions.** These are not subtracted.
- **Deductible traditional IRA contributions.** These are subtracted, as the deduction §219 allows [S42 §219(b)(1)]. They reduce AGI.
- **HSA contributions.** These are subtracted, as the deduction §223 allows [S44 §223(b)(1)]. Whether payroll HSA contributions and an employee's own count the same way for state tax is a state question (§17).
- **Pack state.** `contribute` records each period's pre-tax amount per person as an effect, and `tax` reads it.

### 11.8 `FederalMaximum` †
docs/07 Appendix A moves eelozano's `ContributionRule::FederalMaximum` to the US pack. It means "contribute as much as federal law allows to this account". Proposed rule:
- **What it's worth.** For a flagged account, the employee amount for the period is the person's remaining room for that account's kind. That room is whichever applies:
  - §11.1 with catch-up;
  - §11.4, after the phase-out on the period's AGI;
  - §11.5;
  - §11.6, over the months covered.
- **The pay cap.** It is capped at the period's `Earnings`, except for an HSA or an IRA under §219(c).
- **A stub period.** The room is the year's room less year-to-date contributions, which are a fact of the first period. With no year-to-date facts, the room is scaled by `PeriodCtx::fraction`, the same as eelozano.
- **A shared limit.** A flagged 401(k) and a flagged 403(b) share one §402(g) limit. They are filled in the order the user lists the accounts. The same holds for a SIMPLE IRA's deferrals within §402(g), the IRA limit, and the household's one HSA family limit.
- **Never above a limit (#81 review).** `PackMaximum` asks for as much as federal law allows, so on an account under it any member amount over a legal limit is **refused** with the warning that names the limit, including the SIMPLE IRA limits and the HSA limit, whose excess is otherwise credited (§11.5, §11.6). An account with explicit amounts keeps the credited excess.
- **The HSA's employer money.** An HSA's maximum leaves room for the employer money that lands under the same limit: its own fixed share and its match on the member's amount, and the employer money of the owner's other HSAs and, under a family limit, of the household's family-coverage HSAs (§11.6, §9 Q22).
- **The period's other contributions (#81 review).** The core asks for the maximum before it sends the period's requests, so the pack estimates them from the scenario's planned contributions: what `contribute` will work out first (the account's own other rules; for an IRA, every other kind's, so its MAGI is net of the period's deferrals; otherwise, earlier accounts in plan order), and an earlier flagged account at its own maximum. The estimate follows the core's rules but not its every detail (earnings stand for salary, and a part-period rule's share is its share of the months). Each maximum is worked out once, in that order. A contribution whose dates can't be resolved, or that an event scales, is named with `us.pack_maximum_estimated` and its reason, for each flagged account whose limit it shares. A date on a debt's cleared month is resolved from the debt's own schedule; a debt an event overpays, sells or takes out has a month only the core's run settles, so only the contributions anchored on it are left out (`debt_cleared_date_unknown`).

⚠ **Seam U10.** In the core, `ContributionRule` has only `PercentOfEarnings` and `FlatAmount`. The flag would have to be pack data on `AccountPolicy`, and `contribute` would replace the requested amount. `contribute` returns `to_pot` and `refused` but can only reduce a request, not raise it. Whether a zero-amount contribution even creates a request was not checked. §8 gives options.

---

## 12. Social Security

### 12.1 What the pack takes as input
- **Where.** On Income, in "Add or change a pension income", as it pays a yearly amount (docs/07 §11.2, #570, #573).
- **The primary insurance amount.** The pack does **not** compute it. The user enters each person's **benefit at full retirement age** (the primary insurance amount, PIA) in today's money, as on their Social Security statement (accepted, §9 Q17).
  - The pack does not compute the PIA formula (42 U.S.C. §415(a)), earnings records or bend points. None of them was read.
  - What the statement assumes about future earnings was not read either. ssa.gov refused every automated request on 2026-12-02 and 2026-12-03, so no ssa.gov page is cited.
- **Claim month.** This is a decision on the scenario: a year and month, from 62 to 70 (§12.3, §12.4).
- **Starting point.** The PIA grows from today with the COLA assumption (§12.5). The claim adjustment (§12.3, §12.4) is applied to it.
- **Model at 1.0.**
  - `EntitlementSpec` `us.social_security`. Facts: the PIA and, optionally, "already receiving", with the monthly amount in payment. Decision: the claim month.
  - `entitlement_streams` yields a `Character::StatePension` stream for each person from the claim month, ending `AtDeath` (person).
  - §12.6 adds the survivor stream.
  - The PIA is taken as given; any rule that would change it is outside the pack.

### 12.2 Full retirement age by year of birth †
The statute sets "retirement age" by the year in which a person reaches "early retirement age", which is **62** for an own benefit and **60** for a widow(er)'s benefit [S56 42 U.S.C. §416(l)(1)–(2)]. The increase is two-twelfths of a year for each year in the two phase-in bands [S56 §416(l)(3)].

- **Attaining an age.** A person attains an age "on the first moment of the day preceding the anniversary of his birth" [S57 20 CFR 404.2(c)(4)]. So someone born on **1 January** reaches 62 on 31 December of the year before. That puts them in the **previous** birth year's row, for both tables below †.
- **Own retirement benefit.** The bands are by the year the person reaches 62 [S56 §416(l)(1)]:

| Reaches 62 in | Born (with the 1 January rule) | Full retirement age |
|---|---|---|
| before 2000 | 1937 or earlier | 65 |
| 2000, 2001, 2002, 2003, 2004 | 1938, 1939, 1940, 1941, 1942 | 65 + 2, 4, 6, 8, 10 months |
| 2005–2016 | 1943–1954 | 66 |
| 2017, 2018, 2019, 2020, 2021 | 1955, 1956, 1957, 1958, 1959 | 66 + 2, 4, 6, 8, 10 months |
| 2022 or later | 1960 or later | 67 |

- **Survivor benefit †.** The same law applied at 60 gives a different table [S56 §416(l)(1)–(2)]:

| Reaches 60 in | Born (with the 1 January rule) | Survivor full retirement age |
|---|---|---|
| before 2000 | 1939 or earlier | 65 |
| 2000–2004 | 1940–1944 | 65 + 2, 4, 6, 8, 10 months |
| 2005–2016 | 1945–1956 | 66 |
| 2017–2021 | 1957–1961 | 66 + 2, 4, 6, 8, 10 months |
| 2022 or later | 1962 or later | 67 |

- **Source of the tables.** Both tables were derived by the spec author from §416(l). ssa.gov's own table could not be read. The Verifier derives them again (§9 Q17).

### 12.3 Claiming before full retirement age †
- **The reduction.** A benefit that starts before full retirement age is reduced by **5/9 of 1%** for each month, up to 36 months [S54 42 U.S.C. §402(q)(1)(A)]. Each month beyond 36 takes **5/12 of 1%** more [S54 §402(q)(9)(A)].
  - **Verifier example.** Full retirement age 67, claim at exactly 62: 60 months. The reduction is 36 × 5/9% + 24 × 5/12% = 20% + 10% = **30%**, so the benefit is 70% of the PIA.
- **Earliest age.** The earliest age is 62 [S56 §416(l)(2)]. The first month is below.
  - **The first month.** The regulation on the first month a person is entitled was not read. It sets whether the person must be 62 for the whole month. **Decided (§9 Q23):** the first month is the month after the 62nd birthday month, except for people born on the 1st or 2nd, who start in the birthday month. The Verifier confirms this from 20 CFR part 404 subpart D.
- **Rounding.** The statute rounds the reduction up to a multiple of $0.10 [S54 §402(q)(8)]. The model doesn't round (P8).
- **Model.** Months before full retirement age = the months from the claim month to the month the person reaches full retirement age. The factor is fixed for life. The model doesn't recompute it at full retirement age (the "adjusted reduction period" of §402(q)(7) is not modelled).

### 12.4 Delayed retirement credits †
- **The credit.** For each month after full retirement age, before 70, in which the person is fully insured and not receiving benefits, the benefit rises by the "applicable percentage". That is **2/3 of 1%** a month for anyone who first becomes eligible (reaches 62) after 2004 [S54 §402(w)(1), (2), (6)(D)], which is 8% a year.
  - **Verifier example.** Full retirement age 67, claim at 70: 36 × 2/3% = **24%**, so 124% of the PIA.
- **No credit after 70.** No months count from the month the person reaches 70 [S54 §402(w)(2)(A)], so claiming later gains nothing. The pack refuses a claim month after the month of the 70th birthday with `us.claim_after_70`.
- **When credits are paid.** Credits earned in a year are applied from the following January, except at 70 [S54 §402(w)(3)]. **Not modelled:** the model applies all credits from the claim month. That overstates the first year's benefit for a claim between full retirement age and 70. The lead accepted this (§9 Q18); it is listed (§10).
- **Fully insured.** Assumed (§10).

### 12.5 Cost-of-living adjustment (COLA)
- **The law.** Benefits rise each year by the rise in the CPI from the third quarter of the previous computation year to the third quarter of this one [S55 42 U.S.C. §415(i)(1)], "rounded to the nearest one-tenth of 1 percent" [S55 §415(i)(1)]. The increase is effective with December benefits [S55 §415(i)(2)(A)(ii)]. The index is the one "prepared by the Department of Labor". Which CPI series that is was not read.
- **Low trust fund.** If the trust fund ratio is low, the statute can use the lower of CPI and wage growth [S55 §415(i)(1)]. Not modelled.
- **Published COLAs.** The figures for benefits paid in 2026 and 2027 were not read, because ssa.gov refused the request. The model doesn't need them: the PIA is entered in today's money.
- **Model at 1.0.** A scenario assumption on the stream's `GrowthRule`: `Inflation` (the default, the pack's inflation path), or `Fixed(rate)`. Either applies from plan start, before and after the claim. The inflation path is floored at zero: no COLA is paid in a year with no CPI rise, so benefits never fall with prices [S55 §415(i)] (lead, #82). A fixed rate is entered as zero or more. In the real system the PIA is indexed by wages before 62 and by COLA after. The model's single index is an assumption, shown on the assumptions page.

### 12.6 The widow(er)'s benefit †
- **Amount.** A widow(er)'s benefit equals the deceased's PIA [S54 §402(e)(2)(A)].
  - **Delayed credits carry over.** If the deceased had delayed retirement credits, the PIA used is the higher benefit they were receiving, with credits counted up to the month before death [S54 §402(e)(2)(C)].
  - **The widow(er)'s limit.** If the deceased took a **reduced** benefit, the widow(er)'s benefit may not exceed the larger of the deceased's reduced benefit and **82½% of their PIA** [S54 §402(e)(2)(D)].
- **Reduction for the survivor's age.** Before the **survivor** full retirement age (§12.2 survivor table), the benefit is reduced. The reduction is 28.5% at 60, falling linearly to zero at full retirement age [S54 §402(q)(9)(B)]. The earliest age is 60 [S56 §416(l)(2)].
- **Own and survivor benefit together.** A person entitled to their own retirement benefit and to a widow(er)'s benefit receives the widow(er)'s benefit only to the extent it exceeds their own [S54 §402(k)(3)(A)]. In effect they receive the larger of the two.
- **Other conditions.** Remarriage, disability before 60 and the length of the marriage were not modelled (§10).
- **Model at 1.0.**
  - **The streams.** When the plan has two married people and the one who dies first has `us.social_security`, `entitlement_streams` yields for the survivor (lead, #82: the survivor needn't have `us.social_security` of their own; without it, their own benefit is nil):
    - their own stream, if any, ending `AtDeath(self)` or, if earlier, where the survivor stream starts;
    - a survivor stream starting `AtDeath(other)` (or at 60, below), paying the larger of their own adjusted benefit and the widow(er)'s benefit at the survivor's age then.
    - **An own claim after the survivor benefit starts (lead, #82).** The survivor stream pays the widow(er)'s benefit alone until the survivor's own claim month, then the larger of the two from that month.
  - **Order of the limit (pending the Verifier, #84).** The widow(er)'s benefit is reduced for the survivor's age first, then held to the 82½% limit.
    
    The core runs to known death months (life expectancy ages), so these boundaries are fixed for the run.
  - **The widow(er)'s age.** If the survivor is under 60 when the other dies, the survivor benefit starts in the month the survivor attains 60, by the same day-before-the-birthday rule as §12.2 [S57] (so a 1st-of-the-month birthday starts the month before), where the reduction is exactly 28.5% (lead, #82). The pack assumes the survivor claims it as soon as possible. Claiming the survivor benefit and the own benefit at different times (to let the own benefit grow) is not modelled (accepted, §9 Q19; listed in §10).
  - **Two unmarried people.** There is no widow(er)'s benefit (docs/07 §19 q10). The pack uses marital status from the plan's filing status (§2).

### 12.7 How benefits are taxed: provisional income †
§86 [S47] sets how much of the benefits are income, per return. The base amounts are **not indexed**: no adjustment appears in §86, and they are fixed dollar figures in the statute [S47 §86(c)]. Let *B* be the benefits received in the year, on the return. Let *M* be modified AGI: AGI worked out without §86 (so without any Social Security), plus tax-exempt interest [S47 §86(b)(2)]. Provisional income is *P* = *M* + *B*/2 [S47 §86(b)(1)].

| | Base amount *b* | Adjusted base amount *a* | Source |
|---|---|---|---|
| Single | $25,000 | $34,000 | [S47 §86(c)(1)(A), (c)(2)(A)] |
| Joint | $32,000 | $44,000 | [S47 §86(c)(1)(B), (c)(2)(B)] |

- If *P* ≤ *b*: none of the benefit is taxable.
- If *b* < *P* ≤ *a*: taxable = min(*B*/2, (*P* − *b*)/2) [S47 §86(a)(1)].
- If *P* > *a*: taxable = min(0.85 *B*, 0.85 (*P* − *a*) + min(the first-tier amount, (*a* − *b*)/2)) [S47 §86(a)(2)]. Here "the first-tier amount" is the amount the line above gives. (*a* − *b*)/2 is $4,500 single and $6,000 joint.
- **Never more than 85%** of the benefit.
- **The torpedo.** Each extra dollar of other income can bring 50 or 85 cents more of benefit into tax. Part 1's `marginal_rate` sees this as a higher margin. The Verifier should check margins across *b* and *a*.
- **Pub 915 example.** Worksheet 1, Example 1 [S142]: single, *B* = $5,980, other income $28,990 (pension, wages and interest). *P* = $31,980; taxable = min(2,990, 6,980 / 2) = **$2,990**.
- **Verifier example.** Joint, *B* = $40,000, *M* = $40,000. *P* = $60,000 > $44,000. First-tier amount = min(20,000, (60,000 − 32,000)/2 = 14,000) = 14,000. Taxable = min(34,000, 0.85 × 16,000 + min(14,000, 6,000)) = min(34,000, 13,600 + 6,000) = **$19,600**.
- **Not modelled.** Married filing separately if the spouses lived together at any time in the year, where the base amounts are zero [S47 §86(c)(1)(C), (c)(2)(C)]. Repayments (§86(d)(2)).
- **Model at 1.0.** `tax` step 3 (§3.8). Tax-exempt interest: the model has none unless an income is characterised `TaxFree`, which the pack treats as neither income nor part of *M*. Listed (§10).

### 12.8 An optional benefit cut (a user assumption, not law)
- **What it is.** A scenario assumption: "from year *Y*, benefits are *p*% lower". It applies to every `us.social_security` stream, own and survivor.
- **Default.** None.
- **How the pack does it.** It splits each stream at January of *Y* and scales the later part.
- **Context, not a figure.** The Social Security Trustees publish yearly projections of the trust funds. The 2026 Trustees Report was **not read**, because ssa.gov refused the request. So the pack offers no default year or percentage and quotes no figure from it. The form's help text may say that the Trustees Report projects the trust funds and that the user chooses whether to model a cut. That matches the brief: context only.
- **Not law.** No cut is law. It is not a scheduled change (§19).

---

## 13. Capital losses and property sales

### 13.1 Capital losses (resolves part 1 Q14) †
- **The deduction against other income.** An individual's capital losses are allowed up to their capital gains, plus the lower of **$3,000** ($1,500 married filing separately) and the excess of losses over gains [S49 §1211(b)].
- **Carry-forward.** A net capital loss is carried to the next year and keeps its character: a net long-term loss stays long-term [S50 §1212(b)(1)]. Nothing in §1212(b) ends the carry-forward, so it lasts for the person's life.
- **What reduces the carry-forward †.** It is reduced by the amount allowed against ordinary income, but only up to "adjusted taxable income" [S50 §1212(b)(2)]. Adjusted taxable income is taxable income plus the allowed loss and the deduction under §151 ("or any deduction in lieu thereof").
  - So in a year where taxable income would be below zero anyway, less of the $3,000 is used up.
  - **Decided (§9 Q24):** the 2025–2028 senior deduction, which §151(d)(5)(C) sets, is a deduction under §151, so it is added back in adjusted taxable income. The Verifier confirms the section it sits in.
- **Joint returns.** Gains and losses on a joint return are netted together, because the couple is one taxpayer on that return (§2).
- **Model at 1.0.** The lead's decision on the UK pack (seam C9: losses carry forward) is applied to the US pack too.
  - **Netting in `tax`.** *G* in step 2 of §3.8 is the return's netted `RealisedGain` + `PropertyGain` for the period, plus any carried-forward loss from pack state.
  - **If *G* < 0.** AGI includes max(*G*, −$3,000), and *A* (§3.5) is zero.
  - **Recording the carry-forward.** `end_period` records the new carry-forward, −*G* − min($3,000, max(0, ATI)). Here ATI is taxable income + the allowed loss + the seniors deduction (§9 Q24).
  - **One character.** Every gain is long-term in the model (U4), so one carry-forward is enough.
  - **As built (#109).** Pack state keeps the carry-forward for each person; a joint return's is kept half for each of the two, so a death leaves the survivor their half. The ATI starts from taxable income before its floor at zero (the Schedule D worksheet takes it negative, so a year of negative taxable income uses less of the $3,000). The deceased's entry is removed and `us.capital_loss_carry_halved` names the half lost.
  - **From before the plan.** The person fact `capital_loss_carryforward` seeds the carry-forward (Orchestrator's ruling on #133). On a joint return the couple's amount is entered once, for either person; the returns add them.
  - **The carry-forward on death.** It is not stated in anything read. Decided (§9 Q24): after a death the survivor keeps only the share of the carry-forward that came from their own sales, and the pack can't tell whose that was. So the pack keeps half. This is a convention, listed in §10.

### 13.2 Selling the main home: the §121 exclusion †
- **The exclusion.** Gain on selling a property is excluded if, in the **5 years** before the sale, the person **owned** it and **used** it as their principal residence for periods adding up to **2 years** [S48 §121(a)]. The exclusion is up to **$250,000** [S48 §121(b)(1)].
- **$500,000 on a joint return** if all three hold [S48 §121(b)(2)(A)]:
  - either spouse meets the ownership test;
  - **both** meet the use test;
  - neither is barred by the two-year rule.
  
  Otherwise a joint return gets the **sum** of what each spouse would get if unmarried. Each spouse is treated as owning the property for any period either owned it [S48 §121(b)(2)(B)].
- **Once every two years.** The exclusion doesn't apply if the person used it on another sale in the 2 years before [S48 §121(b)(3)].
- **Surviving spouse †.** An unmarried person whose spouse has died gets the **$500,000** amount if two things hold [S48 §121(b)(4)]:
  - they sell within **2 years after the date of death**;
  - the joint-return conditions were met immediately before the death.
- **Not modelled.**
  - Gain allocated to periods of "nonqualified use" (after 2008, when the home was not the main residence) is not excluded [S48 §121(b)(5)].
  - Partial exclusions for moves for work or health.
  - The nursing-home rule [S48 §121(d)(7)].
  - Military suspensions.
- **Model at 1.0.** `property_sale` with `PropertyUse::MainHome`.
  - **Gain.** The gain on the share sold is proceeds − costs − share × `cost_basis`. It is split among `owners` by their shares.
  - **Tests as inputs.** The **ownership and use tests are model inputs**: a fact on the property, per owner, "owned and lived in it as their main home for 2 of the 5 years before the sale" (default yes for a `MainHome`). The pack doesn't count months of residence.
  - **Pack state.** The year of each person's last exclusion, for the two-year rule.
  - **Which limit.** Under joint filing, the pack applies $500,000 if (b)(2)(A) holds on those facts. Otherwise it applies each owner's $250,000. In the 2 years after a spouse's death it applies $500,000 to the survivor.
  - **What is taxed.** Gain above the exclusion is `Character::PropertyGain` for each owner, taxed as a long-term gain (§3.5). An excluded gain is not net investment income, because it is not in gross income [S11 §1411(c)].
  - **No cost basis.** If `cost_basis` is `None`, the pack takes the basis as zero and raises `us.no_cost_basis`. That overstates the gain but never understates it (accepted, §9 Q25).
- **As built (#109).** The facts are on the property (`property_schema`): `main_home_tests_met` (default yes, one answer for every owner) and `investment_or_rental`. A spouse who is not an owner is assumed to share the owner's use. The $250,000 and $500,000 are statute constants, not figures. Years are whole tax years and the choice is against the taxpayer: someone with an exclusion in 2026 is barred through 2028, and the survivor's 2 years end with the tax year after the death (Orchestrator's ruling on #133, listed in §10). At a death the core keeps the owners, so a dead owner's share of a sale goes to the survivor; the deceased's exclusion year passes to the survivor. A loss on a main home is floored at zero as for other personal-use property.
- **Basis after a death.** The step-up of a deceased joint owner's share (§1014 [S20]) needs the property's basis reset. That is seam change C8 for accounts. Decided (§9 Q25): the step-up applies to the deceased's share only (§1014(b)(9), not read). For property the reset was not checked, and the seam can't reset it: a death raises `us.property_basis_not_stepped_up` for each property the deceased owned a share of (seam-walkthrough S12).

### 13.3 Other property
- **The gain.** A sale of property that isn't the main home gives each owner, by share, a gain of proceeds − costs − basis. It is `PropertyGain`, long-term, since the model has no holding period (U4). A loss is a capital loss (§13.1).
  - **Personal-use property.** Whether a loss on property held for personal use (a second home) is deductible was not read. Decided (§9 Q25): the pack floors a non-main-home `PropertyGain` at zero unless the property is marked "investment or rental", which can't understate tax (§9 Q25).
- **Depreciation recapture is not modelled.** The unrecaptured §1250 gain on a rental property is taxed at up to 25% (§1(h)), which part 1 §10 lists. The model taxes the whole gain at the long-term rates (§10).
- **Rental gains and NIIT.** A gain on rental property is net investment income (part 1 §3.7).
- **State tax.** This follows §17. Washington's capital gains tax exempts real estate [S80 RCW 82.87.050].

---

## 14. Windfalls: inheritances and gifts
- **Law.** "Gross income does not include the value of property acquired by gift, bequest, devise, or inheritance" [S51 §102(a)]. The **income** from that property afterwards is income [S51 §102(b)(1)].
- **Model at 1.0.**
  - `Character::Windfall` is not income for federal tax or for any state in §17. It doesn't enter AGI, MAGI, provisional income or the IRMAA and ACA tests.
  - Growth on the money after it lands in an account is taxed by that account's rules.
- **Inherited property's basis.** Inherited property takes its value at death as basis [S20 §1014(a)]. A windfall entered as an asset (a property or a taxable account) should carry that value as its `cost_basis`. The form says so.
- **Not modelled.**
  - An inherited IRA or 401(k) from someone other than a spouse. It is not a windfall, because its withdrawals are taxable. Kinds for it are on the post-1.0 list (part 1 Q16).
  - The federal estate and gift taxes, and state inheritance and estate taxes (Appendix B; §10).

---

## 15. Targets, and the ACA ceiling as a warning

### 15.1 Targets (docs/07 §7.4, Appendix C)
- **What a target measures.** Each target is a level of **ordinary** taxable income on the return.
  - **Under joint filing** the scope is `Household`, and *TI* and *A* are the return's. That is case 9 in §7.
  - **For a single filer** the household is that one person. Each of two unmarried people (docs/07 §19 q10) files single, so `target_room` with `person: Some(p)` uses that person's own return.
- **Preferential income sits above.** As in part 1 §3.5, `target_room` = level − (*TI* − *A*).

| Id | Level (ordinary taxable income) | Note |
|---|---|---|
| `us.zero_taxable` | ordinary income that the standard and senior deductions cover: room = max(0, *SD* + *SR* − (AGI − *A*)), since the deductions offset ordinary income first (§3.5) | the "fill the standard deduction" conversion; the bracket formula doesn't work here because *TI* is floored at zero |
| `us.top_of_10` | top of the 10% band for the status and year (§3.2) | |
| `us.top_of_12` | top of the 12% band | part 1 case 9 |
| `us.top_of_22` | top of the 22% band | |
| `us.top_of_24` | top of the 24% band | |
| `us.top_of_32` | top of the 32% band | |
| `us.top_of_35` | top of the 35% band | the 37% band has no top |
| `us.gains_zero_top` | **total** taxable income reaching *Z*, where gains start to be taxed at 15% (§3.5): room = max(0, *Z* − *TI*) | the only target measured on total *TI*, because filling it is about the gains |

- **Bands come from the year.** The tops come from the year's schedule in §3.2 (2026, 2027, and later by the figures timeline).
- **IRMAA tiers are not targets.** They are warnings (§16) because they cliff (docs/07 §6.3).

### 15.2 The ACA premium tax credit: what 2026 law is †
- **The enhanced credit ended after 2025.** The changes that let households above 400% of the poverty line receive the credit, and that lowered the percentages, applied to taxable years "beginning after December 31, 2020, and before January 1, 2026" [S52 §36B(b)(3)(A)(iii), (c)(1)(E)].
- **The 400% ceiling is back from 2026.** An "applicable taxpayer" is one whose household income is at least 100% and does not exceed **400%** of the poverty line [S52 §36B(c)(1)(A)]. The provision that lifted the ceiling ran only to the end of 2025 [S52 §36B(c)(1)(E)].
- **The 2026 percentages.** These come from Rev. Proc. 2025-25 [S53 §.01], up to **9.96%** of household income at 300–400%. The required contribution percentage is 9.96% [S53 §.02].
- **No extension in the text read.** The LII text of §36B, read 2026-12-03, shows Pub. L. 119-21 (4 July 2025) as the latest amendment, and no extension.
  - **Not law.** A search result showed that H.R. 1834, which would extend the enhanced credit through 2028, passed the House on 8 January 2026 and was placed on the Senate calendar on 10 February 2026. The search result was read; the bill was not. Nothing read shows it enacted. It is a proposal, not law (§9 Q26; §19).
- **Pub. L. 119-21 amends §36B from 2026 to 2028.** The eligibility change in subsection (e), such as lawful presence, applies to taxable years beginning after 31 December 2026 [S52, effective-date note to §71301]. The repeal of the special rule in (c)(1)(B), and the removal of the limit on advance payments in (f)(2)(B), apply to taxable years beginning after 31 December 2025 [S52, notes to §71302 and §71305]. Pre-enrolment verification applies after 31 December 2027 [S52, note to §71303] and a special-enrolment exception to plan years beginning after 31 December 2025 [S52, note to §71304]. They were noted, not read in full. They don't change the 400% ceiling.
- **Household income.** It is MAGI: AGI plus excluded foreign income, tax-exempt interest, and the Social Security **not** included in income [S52 §36B(d)(2)(B)]. So all of the Social Security counts.
- **Which poverty line.** It is the one most recently published when open enrolment begins [S52 §36B(d)(3)(B)], which for 2026 coverage means the 2025 guidelines. The guidelines are published by HHS, which is not on this spec's source list. They were **not read**. The lead decided that they are the source for `us.aca_ceiling_near` (§9 Q26).

### 15.3 Model at 1.0: a warning only
- **Not modelled.** ACA subsidies (docs/07 §15.3).
- **When the warning fires.** For a household with a person under 65 marked "buys Marketplace coverage" (a person fact, default no), `end_period` compares the year's household income (§15.2) with 400% of the poverty line for the household size. It raises `us.aca_ceiling_near` when income is within a margin of the ceiling, and `us.aca_ceiling_over` above it.
- **The margin.** Proposed: 10% of the ceiling. That is a convention, not law.
- **The figure.** The ceiling is a pack figure, 400% × the poverty line. Its source is the HHS poverty guidelines (aspe.hhs.gov or the Federal Register), which the lead approved (§9 Q26). They have not been read yet. Until they are, the warning names the rule and the user enters the poverty line.

---

## 16. Medicare: Part B as an expense, IRMAA as a warning

### 16.1 Medicare at 65
- **Entitlement.** Medicare hospital insurance is for a person who "has attained age 65" and is entitled to Social Security benefits, or meets the other tests in the section [S59 42 U.S.C. §426(a)]. Part B's own enrolment section (§1395o) was not read.
- **Model at 1.0.** Milestone `us.medicare_65` at the 65th birthday (§18).
  - **The prompt.** In the period a person reaches 65, the pack raises `us.part_b_premium` (a notice, not a cost). It asks the user to add a Medicare premium expense if the plan has none, and shows the year's standard Part B premium as a hint.
  - **The premium is an expense the user enters.** The pack doesn't add it itself (docs/07 §15.3).
  - **The HSA.** It stops taking contributions from that month (§11.6).

| | 2026 | 2027 | Source |
|---|---|---|---|
| Standard Part B premium, monthly | $202.90 | $209.40 | [S60; S61] |
| Part B deductible, yearly | $283 | $292 | [S60; S61] |

### 16.2 IRMAA: the income-related premium, as a warning †
- **The surcharge.** A Part B enrollee whose modified AGI is above a threshold pays an income-related monthly adjustment amount (IRMAA) on top of the standard premium.
- **Which income †.** The MAGI used for a year's premiums is from the taxable year beginning in the **second calendar year before** [S58 42 U.S.C. §1395r(i)(4)(B)(i)]. The 2027 premium uses 2025 income, and **2026 income sets the 2028 premium**.
- **What MAGI is.** AGI plus tax-exempt interest (and some foreign income) [S58 §1395r(i)(4)(A)]. On a joint return it is the return's MAGI [S58].
- **Life-changing events.** If a death, marriage, divorce or other "major life changing event" means income has dropped significantly, a more recent year can be used [S58 §1395r(i)(4)(C)]. Not modelled. The warning text mentions it.

Part B, 2026 premiums (on 2024 income) [S58; S60]. The thresholds were confirmed from the page text, read 2026-12-03:

| Individual return MAGI | Joint return MAGI | Monthly IRMAA | Total monthly premium |
|---|---|---|---|
| ≤ $109,000 | ≤ $218,000 | $0.00 | $202.90 |
| > $109,000 and ≤ $137,000 | > $218,000 and ≤ $274,000 | $81.20 | $284.10 |
| > $137,000 and ≤ $171,000 | > $274,000 and ≤ $342,000 | $202.90 | $405.80 |
| > $171,000 and ≤ $205,000 | > $342,000 and ≤ $410,000 | $324.60 | $527.50 |
| > $205,000 and < $500,000 | > $410,000 and < $750,000 | $446.30 | $649.20 |
| ≥ $500,000 | ≥ $750,000 | $487.00 | $689.90 |

Part B, 2027 premiums (on 2025 income) [S58; S61]:

| Individual return MAGI | Joint return MAGI | Monthly IRMAA | Total monthly premium |
|---|---|---|---|
| ≤ $112,000 | ≤ $224,000 | $0.00 | $209.40 |
| > $112,000 and ≤ $141,000 | > $224,000 and ≤ $282,000 | $83.70 | $293.10 |
| > $141,000 and ≤ $177,000 | > $282,000 and ≤ $354,000 | $209.40 | $418.80 |
| > $177,000 and ≤ $212,000 | > $354,000 and ≤ $424,000 | $335.00 | $544.40 |
| > $212,000 and < $500,000 | > $424,000 and < $750,000 | $460.60 | $670.00 |
| ≥ $500,000 | ≥ $750,000 | $502.40 | $711.80 |

- **Part D.** It has its own IRMAA at the same thresholds [S60; S61]. Not modelled: Part D premiums are part of the user's expense.
- **Married filing separately.** It has its own tiers [S60; S61] and is not modelled (§2).
- **Model at 1.0: `us.irmaa_near`.**
  - **When it fires.** In `end_period` for tax year *y*, for each return with a person who will be 65 or over at any time in year *y* + 2. The pack compares the year's MAGI with the tier thresholds for year *y* + 2.
  - **Unpublished thresholds.** If *y* + 2's thresholds aren't published, it uses the latest published year's, carried forward by the figures timeline the same way as other indexed figures.
  - **What it reports.** It raises the warning when MAGI is above a tier threshold, or within a margin below one. The proposed margin is 5% of the threshold, which is a convention. The warning names the tier, the premium year, and the monthly amount per person.
  - **No cost.** The model never adds the surcharge to spending (docs/07 §6.3, §15.3).
  - **Stub period.** The warning uses the year's MAGI, so in a stub period it waits for year-to-date facts. Without them it isn't raised for the stub year.

---

## 17. State income tax (docs/07 §19 q7)

### 17.1 The proposed verified set, and the cut-off †
Population is the Census Bureau's Vintage 2025 estimate for 1 July 2025 [S62; S63]. The release is CB26-20, 27 January 2026. Vintage 2026 is scheduled for December 2026 and was not out on 2026-12-03 [S64].
- **US total.** 341,784,857 [S63].
- **States with no tax on wages.** These are AK, FL, NV, NH, SD, TN, TX, WA and WY. Together they have 77,447,082 people, **22.7%** of the US [S63; the sum is the author's arithmetic].
- **The five most populous states with an income tax.** They are CA 39,355,309 (1st), NY 20,002,427 (4th), PA 13,059,432 (5th), IL 12,719,141 (6th) and OH 11,900,510 (7th). Together they have 97,036,819, **28.4%** [S63].
- **The next five.** They are GA 11,302,748, NC 11,197,968, MI 10,127,884, NJ 9,548,215 and VA 8,880,107. Together they have 51,056,922, **14.9%** [S63].
- **Proposal: the verified set is the nine states without a wage tax plus the ten most populous states with one.** Together they hold **66.0%** of the population.
  - **The cut-off.** The ten taxed states in the set each have 8.88 million people or more (2.6% of the US or more). The next state by population, Washington (13th), is already in the set as a no-tax state. The first state left out is Arizona (14th, 7,623,818, 2.2%), and every state left out is smaller. Ten is where the list stops adding a state of more than 2.5% of the population.
  - **What the user sees outside the set.** Every other state gets the user-entered rate (§17.9). That covers 34.0% of people.
- **What this part researched.** It covers the nine no-tax states and the five largest taxed states in detail (§17.2–§17.8). The lead decided that the state research issue (#73) researches GA, NC, MI, NJ and VA before they join the set (§9 Q33).
- **The second five (issue #73, 2026-12-03).** GA, NC, NJ and VA are now researched (§17.10, §17.11, §17.13, §17.14). Michigan is **not**: no Michigan official host could be reached (§17.12). Where each stands for 2026:

| State | §  | 2026 | 2027 | What holds it back |
|---|---|---|---|---|
| Georgia | §17.10 | ready to build, from the enacted Act and the Department | 2026's rate and standard deduction carry forward with a warning; the $70,000 cap goes in | decided: Q43, Q44 |
| North Carolina | §17.11 | ready to build, from Department publications only | 3.99% carries forward with a warning | decided: Q45, Q46 |
| Michigan | §17.12 | **not researched**; stays under §17.9; not in the verified set | — | decided: Q47 |
| New Jersey | §17.13 | ready to build, from Division publications only (no statute read) | no change found; statute not read | decided: Q48–Q51, Q58, Q59 |
| Virginia | §17.14 | ready to build, from the Code and the Department | known (standard deduction $9,200 / $18,400) | decided: Q52, Q53 |

  - **Proposal.** The verified set is the nine no-tax states plus CA, NY, PA, IL, GA, NC, NJ and VA, with OH (§17.8) joining when its figures can be read. The lead decided the open questions of each state in §9 Q43–Q62 (#98). Two changes follow: Michigan stays under §17.9 and is not in the set (§9 Q47), and New Hampshire stays out of the set until a page is read, with the user entering the rate (0) (§9 Q54).
- **Sources.** Every state source below was read 2026-12-02 or 2026-12-03. Where a statute site refused the request, the item says so.

### 17.2 How the pack applies state tax
- **The region.** `regions()` lists the verified set plus `other`. `PeriodCtx::region` is the household's state for the period.
- **Moves.** The region in force at the end of a period applies to the whole period (docs/07 §7.7). Part-year residence, and tax on a former state's source income, are not modelled. That is case 11 in §7.
- **A separate tax line.** `tax` adds a state line to `TaxResult::lines`. State tax isn't deductible federally in the model, because itemising is not modelled (part 1 §10).
- **Same filing status.** The state return uses the federal filing status, except in PA (§17.6). CA, NY, IL and OH all say to use the federal status [S67; S70; S75; S78].
- **Margins.** These include the state tax.
- **Stub period.** State bands and deductions are scaled the same as federal ones (§3.8).
- **Which source wins (decided, §9 Q40(b), Q43–Q62).** Where a state's statute was read verbatim, the pack follows the statute. Otherwise it follows the department's printed figures, and notes any difference from the arithmetic.
- **Not modelled.** Local income taxes (New York City and Yonkers, Ohio municipal and school-district taxes, Pennsylvania local earned income tax) and state credits not named below.

### 17.3 States with no tax on wages or retirement income

| State | 2026 | Source | Confirmed how |
|---|---|---|---|
| Alaska | no individual income tax; repealed by the 1980 Legislature (AS 43.20) | [S87] | Department page, opened in full by the Citation Checker 2026-12-03 |
| Florida | no personal income tax | [S84] | Department brochure, opened in full by the Citation Checker 2026-12-03 |
| Nevada | no personal income tax | [S85] | Department page, opened in full by the Citation Checker 2026-12-03 |
| New Hampshire | the Interest and Dividends Tax is repealed for taxable periods beginning after 31 Dec 2024; NH never taxed wages. Not in the verified set until a page is read: the user enters the rate (0) (§9 Q54) | none confirmed | **NOT CONFIRMED** by a fetch: revenue.nh.gov returned 403 and gc.nh.gov reset the connection. Tried again 2026-12-03 (#73): revenue.nh.gov, nh.gov and gencourt.state.nh.us returned 403 or refused, to curl and to the fetch tool. Search excerpts of the NH DRA (Technical Information Release 2025-001) and of RSA 77:1 say "repealed … effective January 1, 2025". See §9 Q27 |
| South Dakota | no personal income tax | [S88] | Department page, opened in full by the Citation Checker 2026-12-03 |
| Tennessee | the Hall income tax (on interest and dividends) is "fully repealed for tax years beginning on or after January 1, 2021"; it never applied to wages | [S83] | Department manual, read |
| Texas | no personal income tax; Const. Art. 8 §24-a: "The legislature may not impose a tax on the net incomes of individuals" (added 5 Nov 2019). §24-b, added 4 Nov 2025, also bars a tax on individuals' realized or unrealized capital gains | [S86] | **Verified**: constitution text read verbatim on the Texas Legislature's file server, 2026-12-03 (#73) |
| Washington | no tax on wages or retirement income for 2026 and 2027; a capital gains excise tax (§17.3.1); an income tax from 2028 (§19) | [S80; S81; S82] | Statute and department pages, read |
| Wyoming | no personal income tax: "Wyoming does not possess an individual or corporate income tax" [S96]; the Legislative Service Office lists the individual income tax rate as 0% [S97 p. 9] | [S96; S97] | **Confirmed** by the State's own site and the Legislature's staff, read verbatim 2026-12-03 (#73). No revenue department page says so: revenue.wyo.gov and its excise division pages do not mention income tax. §9 Q54 |

- **Model.** For AK, FL, NV, SD, TN, TX and WY the state line is zero.
- **Decided (§9 Q54).** The lead accepts the two Wyoming sources [S96; S97]. New Hampshire stays out of the verified set until a page is read; it takes the user-entered rate (§17.9), which the user enters as 0.
- **After #73.** Every row is confirmed from an official page except New Hampshire, whose hosts refuse automated requests (§9 Q54). Texas is now verified [S86].

#### 17.3.1 Washington's capital gains excise tax †
- **Rate.** **7%** of Washington capital gains, plus **2.9%** of the part above **$1,000,000**, from 1 January 2025 [S80 RCW 82.87.040]. The top rate is 9.9%.
- **Standard deduction.** It is per individual, but spouses or domestic partners share **one** deduction "regardless of whether they file joint or separate returns" [S80 RCW 82.87.060]. The base is $250,000, indexed. The department lists **$278,000 for 2025 and $290,000 for 2026** [S81].
  - The 2027 figure was not published on the page read. The indexing section (RCW 82.87.150) was not read (§9 Q28).
- **Exempt.** All real estate, and assets held in 401(k), 403(b), 457(b), IRA, Roth IRA and similar retirement accounts [S80 RCW 82.87.050].
- **Model at 1.0.**
  - **What is taxed.** The state line = 7% × max(0, *G*ᵂ − deduction) + 2.9% × the sum, over each person, of max(0, that person's *G*ᵂ − $1,000,000). The $1,000,000 is per person [S80 RCW 82.87.040(1)(b)]; spouses share only the standard deduction (§9 Q28, Q41). *G*ᵂ is the period's netted `RealisedGain` from taxable accounts. `PropertyGain` is excluded.
  - **Losses.** The tax starts from the federal net long-term gain [S80 RCW 82.87.020; S82 p. 7 describes a 2026 change to that definition]. So losses net as they do federally within the year.
  - **Carry-forward.** None: a negative gain has no carryover or carryback, except a federal carryforward attributable to sales allocated to Washington [S80 RCW 82.87.040(3)] (§9 Q41).
  - **Where the $1M is applied.** Per person: RCW 82.87.040(1)(b) taxes "the portion of an individual's Washington capital gains exceeding $1,000,000" [S80] (decided, §9 Q28, Q41).

### 17.4 California (2026) †
- **Rates.** 2026 schedules, published by the FTB [S65]. Each row is the upper bound of a band; the rate applies to the income in that band.

| Rate | Single (Schedule X), over – not over | Joint (Schedule Y), over – not over |
|---|---|---|
| 1% | $0 – $11,456 | $0 – $22,912 |
| 2% | $11,456 – $27,157 | $22,912 – $54,314 |
| 4% | $27,157 – $42,861 | $54,314 – $85,722 |
| 6% | $42,861 – $59,498 | $85,722 – $118,996 |
| 8% | $59,498 – $75,197 | $118,996 – $150,394 |
| 9.3% | $75,197 – $384,109 | $150,394 – $768,218 |
| 10.3% | $384,109 – $460,927 | $768,218 – $921,854 |
| 11.3% | $460,927 – $768,213 | $921,854 – $1,536,426 |
| 12.3% | over $768,213 | over $1,536,426 |

- **Behavioral Health Services Tax.** Another **1%** on taxable income over **$1,000,000**, the same for every status [S67 line 62].
- **Standard deduction 2026.** **$5,900** single and **$11,800** joint [S66].
- **Exemption credits 2026.** Personal: **$158** single and **$316** joint. Senior (65+): one more credit per person, **inferred** to be at the personal amount: [S66] prints only $158 single and $316 joint (the joint row is for the personal and senior exemption credit amount for joint filers or surviving spouses), and the $153 senior figure is from the 2025 booklet [S67] (§9 Q39).
  - **The phase-out.** Credits are reduced at high AGI. In 2025 that started above $252,203 single and $504,411 joint, at $6 per credit per $2,500 [S67, AGI Limitation Worksheet].
  - **2026 thresholds: not published.** The FTB says the complete 2026 amounts follow "in late December" [S66]. **Decided (§9 Q29):** no estimate. Later years follow the pack's indexing rule from the last published year (2025), and the Figures screen says so.
  - **How the pack holds it.** The figures hold the published 2025 starts (`ca_credit_phaseout_published_single` and `_joint`, with `ca_credit_phaseout_published_year`). A year's own start (`ca_credit_phaseout_single` and `_joint`) of **0 means not published**: the run derives it from the 2025 start by the pack's indexing rule (unchanged when later years are held), so entering 0 uses the derived value. Any other value is used as entered; when the FTB publishes 2026 it is entered as a figures update.
  - **Warning.** `us.figure_derived`, once a run for each derived figure, for a plan in California: "The figure shows 0 because the FTB has not published a 2026 value. The run uses {used}, the {published_year} value of {published} indexed at the plan's inflation assumption (not indexed when later years are held)." Data: the figure, the published value and year, the value used and whether later years are held (§9 Q29).
- **Indexing.** Brackets, the standard deduction and credits rise each year by the California CPI, June to June: 3.4% for 2026 [S66]. 2027 figures are not published.
- **The Tax Table.** The schedules apply when taxable income is over $100,000; below that the Tax Table is used [S65]. The model uses the schedules at every income, the same as part 1 §3.3.
- **Income.**
  - **Starting point.** California starts from **federal AGI** with Schedule CA adjustments [S67].
  - **Social Security is excluded** [S67 Schedule CA line 6].
  - **IRA, pension, 401(k) and 457 distributions are taxed** as federal, with "generally, no adjustments" [S67 lines 4–5].
  - **Capital gains are ordinary income:** "No special rate for long term capital gains exists" [S67 line 7a].
- **HSA.** California's treatment of HSAs was not read. Listed in §10 (§9 Q29).
- **Statute text: NOT CONFIRMED.** leginfo.legislature.ca.gov returned 403 for R&TC §§17041, 17043, 17054, 17073.5 and 17087. Every figure here is from FTB publications.
- **Model.**
  - CA taxable income = federal AGI − taxable Social Security − standard deduction. The schedule applies to it, plus the 1% over $1M, less exemption credits after the phase-out.
  - The Roth conversion and RMD amounts flow through federal AGI.
  - Year 2026 is a built-in year once the lead accepts the FTB schedules. 2027 waits for the FTB.

### 17.5 New York State (2026) †
**Re-read verbatim on 2026-12-03 (issue #73).** §601, §612 and §614 were read in full from the Senate's own law PDFs [S68; S69; S90], and the 2025 Act that set the tables was read against them [S89]. The 2026 budget law does not amend §601 or §614 [S92]. What changed from the first reading is listed at the end of this section.

- **Rates.** Tax Law §601, for tax years "after two thousand twenty-five and before two thousand twenty-seven" [S68 §601(a)(1)(B)(vii), (c)(1)(B)(vii)]. The author checked each base amount against the bands, and all agree.

| Rate | Single, over – not over | Joint, over – not over |
|---|---|---|
| 3.9% | $0 – $8,500 | $0 – $17,150 |
| 4.4% | $8,500 – $11,700 | $17,150 – $23,600 |
| 5.15% | $11,700 – $13,900 | $23,600 – $27,900 |
| 5.4% | $13,900 – $80,650 | $27,900 – $161,550 |
| 5.9% | $80,650 – $215,400 | $161,550 – $323,200 |
| 6.85% | $215,400 – $1,077,550 | $323,200 – $2,155,350 |
| 9.65% | $1,077,550 – $5,000,000 | $2,155,350 – $5,000,000 |
| 10.3% | $5,000,000 – $25,000,000 | $5,000,000 – $25,000,000 |
| 10.9% | over $25,000,000 | over $25,000,000 |

- **2027–2032 (law).** The same bounds, at 3.8, 4.3, 5.05, 5.3, 5.8, 6.85, 9.65, 10.3 and 10.9% [S68 §601(a)(1)(B)(viii), (c)(1)(B)(viii)]. The statute prints base amounts, each built from the previous rounded one:
  - Joint: $652, $929, $1,146, $8,229, $17,605, $143,107, $417,616, $2,477,616.
  - Single: $323, $461, $572, $4,110, $11,926, $70,983, $449,499, $2,509,499.
  - **The Department's description.** Rates for certain brackets are "permanently reduced gradually over two years" from 2026, and the high-income rates are extended through 2032 [S71].
- **From 2033 (law)** [S68 §601(a)(1)(B)(ix), (c)(1)(B)(ix)]. The 9.65%, 10.3% and 10.9% bands end:

| Rate | Single, over – not over | Joint, over – not over |
|---|---|---|
| 3.8% | $0 – $8,500 | $0 – $17,150 |
| 4.3% | $8,500 – $11,700 | $17,150 – $23,600 |
| 5.05% | $11,700 – $13,900 | $23,600 – $27,900 |
| 5.3% | $13,900 – $80,650 | $27,900 – $161,550 |
| 5.8% | $80,650 – $215,400 | $161,550 – $323,200 |
| 6.85% | $215,400 – $1,077,550 | $323,200 – $2,155,350 |
| 8.82% | over $1,077,550 | over $2,155,350 |

  Base amounts: single $323, $461, $572, $4,110, $11,926, $70,983; joint $652, $929, $1,146, $8,229, $17,605, $143,107.
- **Bands are not indexed.** §601 has no indexing provision; it was read in full [S68]. §601-a indexed the tables and the standard deduction for 2013–2017 only [S91] (§19).
- **Supplemental tax †.** When NY AGI is over **$107,650**, for every filing status, a supplemental tax recaptures the benefit of the lower brackets [S68 §601(d-5)]. NY tax = the table tax on NY taxable income + the supplemental tax. It needs **NY AGI** (*A*) as well as NY taxable income (*T*). With tab(*T*) the 2026 table tax and *f*(*x*) = min(50,000, *x*) ÷ 50,000:
  - *A* ≤ $107,650: no supplemental tax.
  - *A* > $25,000,000: supplemental tax = 10.90% × *T* − tab(*T*), so the total is 10.9% of *T* [S68 (d-5)(1)(B), (3)(B)].
  - Otherwise: the supplemental tax is "the sum of the recapture base and the product of (i) the incremental benefit and (ii) the phase-in fraction" [S68 (d-5)(1)(A)(iv), (3)(A)(iv)]. The row is chosen by *T*; the phase-in fraction is *f* of the applicable amount, which is computed from *A*:

  *Joint* [S68 (d-5)(1)(A)]

| *T* over | *T* not over | Recapture base | Incremental benefit | Applicable amount |
|---|---|---|---|---|
| $27,900 | $161,550 | $0 | $333 | *A* − $107,650 |
| $161,550 | $323,200 | $333 | $807 | *A* − $161,550 |
| $323,200 | $2,155,350 | $1,140 | $3,071 | *A* − $323,200 |
| $2,155,350 | $5,000,000 | $4,211 | $60,350 | *A* − $2,155,350 |
| $5,000,000 | $25,000,000 | $64,561 | $32,500 | *A* − $5,000,000 |

  If *T* is less than $27,900: supplemental tax = (5.40% × *T* − tab(*T*)) × *f*(*A* − $107,650).

  *Single* [S68 (d-5)(3)(A)]

| *T* over | *T* not over | Recapture base | Incremental benefit | Applicable amount |
|---|---|---|---|---|
| $80,650 | $215,400 | $0 | $567 | *A* − $107,650 |
| $215,400 | $1,077,550 | $567 | $2,047 | *A* − $215,400 |
| $1,077,550 | $5,000,000 | $2,614 | $30,172 | *A* − $1,077,550 |
| $5,000,000 | $25,000,000 | $32,786 | $32,500 | *A* − $5,000,000 |

  If *T* is less than $80,650: supplemental tax = (5.90% × *T* − tab(*T*)) × *f*(*A* − $107,650).
  - **2027–2032** [S68 (d-6)]. The same form, including the $25,000,000 rule. Joint: the rate in the first line is 5.30%, and the base and benefit pairs are 0/333, 333/808, 1,141/3,393, 4,534/60,350 and 64,884/32,500. Single: 5.80%, and 0/568, 568/2,261, 2,829/30,172 and 33,001/32,500.
  - **From 2033** [S68 (d-7)]. There is no $25,000,000 rule and no upper limit. Joint: 5.30%; 0/333, 333/808, 1,141/3,393, and above $2,155,350, 4,534/42,461 with applicable amount *A* − $2,155,350. Single: 5.80%; 0/568, 568/2,261, and above $1,077,550, 2,829/21,228 with applicable amount *A* − $1,077,550.
  - **How the Department's worksheets differ.** The 2025 worksheets [S70 pp. 34–37] compute the first band as (5.5% joint, 6% single, × *T* − table tax) × fraction, not a fixed benefit, and round the fraction to four decimals. For 2026 that gives $332.60 joint and $567.35 single where the statute prints $333 and $567. The 2026 worksheets are not published. **Decided (§9 Q55):** the pack uses the statute's fixed figures ($333 and $567 for 2026; the (d-6) and (d-7) figures later).
  - **Worked examples, 2026** (statute formula). Joint, *A* = $150,000, *T* = $133,950: tab = $1,174 + 5.40% × $106,050 = $6,900.70; supplemental = $333 × $42,350 / $50,000 = $282.05; total **$7,182.75**. Single, *A* = $120,000, *T* = $112,000: tab = $4,191 + 5.90% × $31,350 = $6,040.65; supplemental = $567 × $12,350 / $50,000 = $140.05; total **$6,180.70**. The Verifier should repeat them.
  - **Decided (§9 Q55).** The pack models the supplemental tax, from the text above, for 2026, 2027–2032 and 2033 on. This replaces Q30's warning-only decision, so the warning `us.ny_supplemental_tax_not_modelled` is not raised.
  - **Not decided (§9 Q55(b)).** The value for *T* exactly at $27,900 joint or $80,650 single, which falls in neither the "less than" rule nor the first table row. The lead did not rule on it.
- **Standard deduction.** **$8,000** single and **$16,050** joint [S70]. The separate $3,100 for a single person claimed as a dependant and the $11,200 for head of household [S70 p. 10] are not offered at 1.0 and are listed in §10 (§9 Q60). §614 sets $7,500 and $15,000, "adjusted by the cost of living adjustment prescribed in section six hundred one-a … for tax years two thousand thirteen through two thousand seventeen" only [S90 §614(a), (b), (f); S91]. So the amounts are frozen at the 2018 figures, and 2026 is the same as 2025. The statute does not print the adjusted figures; they come from S70. There is no personal exemption.
- **Income.**
  - **Starting point.** NY AGI is federal AGI "with the modifications specified in this section" [S69 §612(a)].
  - **Social Security.** Subtracted "to the extent includible in gross income" federally [S69 §612(c)(3-c)].
  - **New York State, local government and federal pensions.** Subtracted to the extent federally taxable, with no dollar limit [S69 §612(c)(3)(i)–(ii); S70 line 26].
  - **Pension and annuity exclusion †.** Up to **$20,000 per person**, for amounts received after the person has "attained the age of fifty-nine and one-half" [S69 §612(c)(3-a); S70 line 29].
    - **IRA and self-employed (Keogh) plan distributions** count "whether or not the payments are periodic in nature" [S69 (3-a)].
    - **Employer-plan payments** (401(k), 403(b), 457, private pensions) count only as "periodic payments attributable to personal services performed by such individual prior to his retirement from employment" [S69 (3-a)].
    - **A lump-sum distribution** taxed under §603 does not count [S69 (3-a)].
    - **Married couples.** On a joint return it is computed as if each spouse filed separately; neither can use the other's unused part [S69; S70].
    - **Beneficiaries.** A payment to a beneficiary is treated as a pension of the decedent, regardless of the beneficiary's age, and the decedent's $20,000 is shared among beneficiaries [S69 (3-a), last sentence; S70 line 29].
    - **Cap shared with the disability exclusion.** (3-a) and (3-b) together cannot exceed $20,000 [S69 (3-b)]. The disability exclusion is not modelled.
  - **Tips.** From 2026, up to $25,000 of tips allowed federally under §224 is subtracted [S69 §612(c)(48)]. Not modelled (§10).
  - **Capital gains.** Taxed in the same schedule. §601 has no preferential rate; it was read in full [S68].
- **Model.**
  - NY AGI = federal AGI − taxable Social Security − government pension income (a person fact, "Receives a government pension", default no; decided on #83, §10) − Σ per person min($20,000, that person's qualifying amounts received from 59½).
  - A Roth conversion after 59½ counts toward the $20,000, as an IRA distribution "whether or not the payments are periodic in nature" (decided, §9 Q56; this reverses Q30's "no").
  - The $20,000 exclusion is applied to all `PensionTaxable`, `Annuity` and non-government `DefinedBenefit` income. The law allows periodic payments from employer plans and IRA or annuity distributions in any form, but not lump-sum 401(k), 403(b) or 457 distributions [S69 §612(c)(3-a); S70 line 29]. The simplification is kept and listed in §10 (§9 Q40).
  - NY taxable income = NY AGI − standard deduction. NY tax = table tax + supplemental tax (decided, §9 Q55).
  - New York City and Yonkers taxes are not modelled.
- **What changed in the verbatim re-read (#73).**
  1. Clause citations corrected to §601(a)(1)(B) and (c)(1)(B); (d-6) and (d-7) added.
  2. The 2033 table, which was "not extracted", is now given in full, with its base amounts.
  3. "Above $25,000,000 the whole income is taxed at 10.9%" is now precise: the test is on NY **AGI**, the total is 10.9% of NY **taxable income**, and from 2033 the rule no longer exists.
  4. The supplemental tax formula is now stated (it was "read only in summary").
  5. Government pensions: "subtracted in full" became "to the extent federally taxable, with no dollar limit", the statute's words.
  6. The $20,000 exclusion: the statute admits employer-plan payments only when periodic, and excludes §603 lump sums; the beneficiary rule and the shared cap are added. The first reading said it "covers IRA, 401(k), 403(b) and 457 payments".
  7. The standard deduction now rests on §614 and §601-a, read verbatim (it rested on a fetch summary not listed as a source).
  8. New: §612(c)(48), the 2026 tips subtraction.
  9. The rates, bounds, $107,650 trigger, $20,000, 59½, the starting point, the Social Security subtraction and the absence of indexing and of a gains rate are confirmed. NYS-50-T-NYS cites "Chapter 59 of the Laws of 2025 (Part A)" for the rate cuts [S93 p. 3], but the enacted bill puts them in **Part B** [S89]; Part B is cited here.

### 17.6 Pennsylvania †
- **Rate.** **3.07%** flat [S72 Act 2 of 1971 §302; S73 p. 1]. The statute has no end date, so 2026 is 3.07%. The 2026 forms are not published.
- **No standard deduction or exemption.**
  - **Tax forgiveness.** Starts at eligibility income of $6,500 single and $13,000 married, plus $9,500 per dependant [S74, tax forgiveness page, no year shown]. Not modelled. Without it the tax on low incomes is overstated (§10).
- **Classes of income †.** PA does **not** start from federal AGI. It taxes eight classes of income [S74 Brief Overview]. A loss in one class can't reduce another. There is no carryback or carry-forward [S74].
- **Spouses.** On a joint return each spouse's income and losses are worked out separately [S73 p. 7].
- **Retirement income †.**
  - **The statute.** "Payments commonly recognized as old age or retirement benefits paid to persons retired from service after reaching a specific age or after a stated period of employment" are not compensation [S72 §301].
  - **Employer plans.** A distribution is exempt when three things hold: it comes from an eligible plan, the plan's age or service condition is met, and the person has retired from that employer [S74 Gross Compensation]. Otherwise it is taxable to the extent it exceeds contributions already taxed. PA taxes employee contributions when they are made.
  - **IRAs.** A distribution is exempt "so long as the taxpayer is not required to pay a penalty for early withdrawal" [S74, citing PIT Bulletin 2008-01].
  - **Social Security** is not taxable [S74].
- **Gains.** Net gains from the disposition of property are their own class and are taxed [S74].
- **Model.**
  - PA tax per person = 3.07% × (`Earnings` **without** subtracting pre-tax deferrals + `Interest` + `Dividends` + `Rental` + max(0, that person's net gains)).
  - **Retirement withdrawals.** Add `PensionTaxable` and `Annuity` only from accounts whose `access` is `Penalised` (an early withdrawal) or, for employer plans, before the person's retirement month.
  - **No PA basis.** PA's own basis in plan contributions is not tracked, so a taxable early withdrawal is taxed in full (§10).
  - **Retirement month.** It stands for "retired from that employer" (U5).
  - **Statute site.** palegis.us was reachable. The Department's site now redirects from revenue.pa.gov to pa.gov.

### 17.7 Illinois
**Re-read 2026-12-03 (issue #73).** The statutes (35 ILCS 5/201, 203, 204) are still **NOT CONFIRMED**: ilga.gov refused every connection, by every path tried (§0). The Department's pages were read instead [S94; S95], and S75–S77 again. What changed: the 65+ age test, the indexing base, the high-income limit's scope, and what Pub. 120 leaves out (marked "(#73)").
- **Rate.** **4.95%** flat, "Effective July 1, 2017" [S94; S75 What's New; S76 "Effective January 1, 2026": "Tax rate 4.95%"]. The statute (35 ILCS 5/201) is **NOT CONFIRMED**: ilga.gov refused connections.
- **Exemption.** **$2,925** per person for 2026 [S76] ($2,850 for 2025 [S75]). Each person 65 or over gets another **$1,000** [S75 line 10].
  - **The age test (#73).** The extra $1,000 is for anyone who "turned 65 at any point during the tax year" [S95], so 65 by 31 December.
  - **No exemption at high income.** None, including the $1,000 additions (#73), if federal AGI is over **$500,000** joint or **$250,000** for any other status [S75 line 10; S95].
  - **2026 figure.** $2,925, from the withholding booklet [S76] and the Department's answer for tax years beginning 1 January 2026 [S95]. The 2026 IL-1040 is not published.
  - **Indexing.** "The standard personal exemption is calculated using the basic exemption amount of $2,050 plus the cost-of-living adjustment" [S95] (#73). The index and rounding rule in 35 ILCS 5/204 were not read (§9 Q31), so the pack takes each year's figure from the Department, and later years follow the pack's indexing rule (§9 Q29's decision).
- **Income.**
  - **Starting point.** Federal AGI [S75 line 1].
  - **Retirement income †.** Subtracted to the extent it is federally taxed, **with no age condition**: qualified plans including 401(k), IRAs including Roth conversions, SEPs, governmental 457 plans, and Social Security [S77 Pub. 120; S75 line 5]. "You may include early distributions from qualified plans and IRAs" [S77].
  - **Capital gains** are taxed at the flat rate [S75].
  - **Not subtracted (#73).** Income "not from a qualified employee benefit plan", including deferred compensation and disability plans that are not government plans, and distributions taxed with ten-year averaging on Form 4972 [S77]. None of these arises in the model.
- **Model.** IL tax = 4.95% × max(0, federal AGI − taxable Social Security − `PensionTaxable` − `Annuity` from those plans − exemptions). Each exemption is $2,925, plus $1,000 per person 65+, and none above the AGI limit.
  - **Defined benefit pensions.** Whether a `DefinedBenefit` pension is subtracted depends on whether it is a qualified plan. **Decided (§9 Q31):** subtract it. The state research issue (#73) reads 35 ILCS 5/203 to confirm.
  - **What Pub. 120 says (#73).** It subtracts income from "a qualified employee benefit plan including 401(k) plans reported on your U.S. 1040 or 1040-SR, Line 5b", a qualified plan being one "defined in Internal Revenue Code (IRC) Sections 402 through 408" [S77]. A private pension from a qualified plan, reported on line 5b, fits that text; government plans are listed separately. This supports Q31's decision, but it is the Department's publication, not 35 ILCS 5/203(a)(2)(F), which is still unread.

### 17.8 Ohio (2025 is the latest published) †
- **2026 and 2027: NOT CONFIRMED.** The 2025 IT 1040 booklet notes "law reference changes per H.B. 96, effective January 1, 2026" [S78].
  - No 2026 schedule was found. The Department's annual rates page covers 2005–2025 [S79]. The 2026 booklet and estimate forms returned 404, and codes.ohio.gov refused connections on 2026-12-02 and 2026-12-03.
  - So the pack has **no 2026 Ohio figures** (§9 Q32).
- **2025 schedule** [S78 p. 18, "accurate as of November 27, 2025"; S79]:
  - 0% up to $26,050;
  - $342 + 2.75% of the excess over $26,050, up to $100,000;
  - $2,394.32 + 3.125% of the excess over $100,000. Both sources print this figure (the 2024 base). The arithmetic from the line above gives $2,375.63 at $100,000, so the printed base is $18.69 higher. The pack uses the printed figure, as Ohio's own schedule (§9 Q40).
- **Personal exemption, per person, by modified AGI (2025)** [S78 p. 17]:
  - $2,400 at $40,000 or less;
  - $2,150 from $40,001 to $80,000;
  - $1,900 from $80,001 to $749,999;
  - $0 at $750,000 or more.
  - **No standard deduction.**
- **Income.**
  - **Starting point.** Federal AGI [S78 p. 16].
  - **Social Security.** Its federally taxable amount is deducted [S78 Schedule of Adjustments line 16].
  - **Pensions, IRAs and 401(k)s** are taxed.
  - **Capital gains** are taxed in the same brackets unless they are business income [S78].
- **Credits** [S78 pp. 28–29, 44]:
  - **Retirement income credit.** Up to **$200** per return, by retirement income received on account of retirement: $0 to $500 gets nothing; then $25, $50, $80 and $130; $8,001 or more gets $200. It requires MAGI less exemptions under $100,000.
  - **Senior citizen credit.** **$50** per return at 65+, with the same income condition.
  - **Joint filing credit.** Amounts not extracted; not modelled.
- **Decided (§9 Q32).** Ohio ships when the 2026 booklet is published (normally about December). Until then an Ohio household uses §17.9 with a warning. Building Ohio from the 2025 schedule would present an unconfirmed year as law.

### 17.9 States outside the verified set
- **The rule.** A user-entered flat rate (docs/07 §15.3). Base (decided, §9 Q33): federal AGI − taxable Social Security, floored at zero. Many states exclude Social Security; most do not tax it in full. This is an approximation, and the help text says so.
- **The lead's choice.** AGI less Social Security, over AGI or federal taxable income (§9 Q33).
- **Warning.** `us.state_rate_user_entered`, once per run, names the state.

### 17.10 Georgia (2026) †
Researched in issue #73, sources read 2026-12-03. The 2026 IT-511 and Form 500 are not published; 2026 comes from the enacted Act and the Department's 2026 publications.
- **Rate.** **4.99%** flat for taxable years beginning on or after 1 January 2026 [S101 §2-1, O.C.G.A. §48-7-20(a.1); S101 §5-1]. The Act took effect on signature on 11 May 2026 and applies to the whole of 2026 [S102 p. 43; S103 p. 3]. The Department confirms 4.99% for 2026 [S103 p. 3; S104]. The 2025 rate was 5.19% [S99 p. 9; S106 §1].

| Year | Rate | Standard deduction, joint | Standard deduction, single | Status |
|---|---|---|---|---|
| 2025 | 5.19% | $24,000 | $12,000 | law [S99 pp. 16–17] |
| 2026 | 4.99% | $30,000 | $15,000 | law [S101 §§2-1, 2-3; S103 p. 3] |
| 2027 | 4.865% | $30,750 | $15,375 | **conditional** (below) |
| each later year | −0.125 points | +$750 | +$375 | conditional, until 3.99%, $36,000 and $18,000 (2034 at the earliest) |

- **The steps from 2027 are conditional †** [S101 §2-1, §48-7-20(a.1); §2-3, §48-7-27(a)(1.1)].
  - **The tests.** Each step is put off one year for each year in which, on 1 December, any of these holds: (i) the Governor's revenue estimate for the next fiscal year is not at least 3% above the current year's; (ii) the last fiscal year's net revenue was not higher than in each of the three years before it; (iii) the Revenue Shortfall Reserve does not exceed the projected cost of the next step.
  - **Who decides.** The Office of Planning and Budget makes the determinations and reports them by 1 December each year. A rate step is put off whenever the standard deduction step is.
  - **2027: NOT CONFIRMED.** No determination dated 1 December 2026 was found. **Decided (§9 Q44):** the pack carries 2026's rate and standard deduction into 2027, and raises `us.ga_2027_step_undetermined`, until the determination is read. The table row for 2027 shows the figures if the step is made.
- **Filing status.** "Use the same status that is on your Federal return" [S99 p. 15].
- **No personal exemption.** Personal exemptions were repealed from 2024, except for dependants [S112 p. 9]. The dependant deduction ($5,000 for 2026 [S101 §2-2]) is not modelled.
- **No addition for age.** The 2025 standard deduction has none [S99 p. 16]. A $1,300 addition is listed for 2021 and 2022 [S111]; none is listed from 2024.
- **Indexing.** None. Later years change only by the steps in the statute [S101].
- **Rounding.** The form rounds the tax to the nearest dollar [S99 p. 17]. The model does not round (P8).
- **Income.**
  - **Starting point.** Federal AGI: "Do not use Federal taxable income" [S99 p. 16, line 8].
  - **Social Security** is subtracted to the extent it is in federal AGI [S99 p. 22, subtraction 5; S108].
  - **Retirement income exclusion †** [S99 pp. 21, 24; S100 Sch. 1 p. 2; S101 §2-3, §48-7-27(a)(5)(A)(xiii)–(xiv)]:
    - **Amounts per person.** Age 62–64, or under 62 and permanently and totally disabled: **$35,000**. Age 65 or over: **$65,000** for 2026, **$70,000** from 2027 [S101 (xiv)]. The 2027 rise has **no condition**.
    - **Per person.** "Each must qualify on a separate basis", and income from jointly owned property is split 50/50 [S99 pp. 21, 24]. Neither spouse can use the other's unused amount [S109] (inferred; §9 Q61).
    - **What counts.** Interest, dividends, capital gains and losses, net rents and royalties, taxable IRA distributions, taxable pensions and annuities, and other income [S100 lines 6–13; S105 §48-7-27(a)(5)(E)(i); S107].
    - **Earned income** counts only up to **$5,000** per person [S105 (E)(i); S100 line 4; S112 p. 9]. S100 line 4 prints no figure; the $5,000 comes from S99 p. 21, S105 and S107 (inferred; §9 Q61). Earning more does not end eligibility. The Department's FAQ and rule still say $4,000 [S108; S109]; the statute and the 2025 form say $5,000.
    - **Losses.** The earned part and the unearned total are each floored at zero, so a loss in one cannot reduce the other [S100].
    - **Not counted.** Social Security and other income not taxed in Georgia [S99 p. 24].
    - **The age test.** Only "62 - 64 years of age" and "65 years of age or older" were read [S99; S100]. **Decided (§9 Q43(a)):** the age counts if it is reached by 31 December. The statute §48-7-27(a)(5)(D) was not read.
    - **No account or early-withdrawal test.** The test is the person's age, not the account.
    - **Roth conversions.** Not stated in the sources. **Decided (§9 Q43(b)):** a conversion is a taxable IRA distribution for the exclusion, because the worksheet follows the federal taxable IRA amount. A person of 62 or over can convert up to the cap free of Georgia tax.
  - **Capital gains** are taxed at the flat rate. No special rate was found; this follows from the AGI starting point and the single rate [S99; S101].
  - **Military retirement exclusion.** Up to $17,500 under 62 for 2026, more with Georgia earned income [S99 p. 21]; changed from 2027 [S110]. Not modelled (§10).
  - **Overtime and tips subtractions,** up to $1,750 each for 2026–2028 [S101 §2-4]. Not modelled.
- **Credits.** The low income credit (federal AGI under $20,000) and the credit for tax paid to another state are not modelled. The one-time surplus credit was for 2025 returns only [S102 p. 41].
- **Model.** For a joint return, sum over both people; for single, one person.
  - **Per person *p*, if 62 or over** (the age convention is §9 Q43):
    - *E*ₚ = min($5,000, max(0, `Earnings`ₚ less pre-tax deferrals)).
    - *U*ₚ = max(0, `Interest`ₚ + `Dividends`ₚ + *G*ₚ + `Rental`ₚ + `PensionTaxable`ₚ + `DefinedBenefit`ₚ + `Annuity`ₚ + `Other(..)`ₚ), with joint items split 50/50. *G*ₚ is *p*'s share of the net gain as it enters federal AGI (after the −$3,000 limit). The shares follow ownership, and joint accounts split 50/50 (decided, §9 Q43(c)).
    - *RIE*ₚ = min(cap, *E*ₚ + *U*ₚ). The cap is $35,000 at 62–64 and $65,000 at 65+ ($70,000 from 2027).
  - *RIE*ₚ = 0 for a person under 62.
  - GA taxable income = max(0, federal AGI − taxable Social Security − Σₚ *RIE*ₚ − standard deduction).
  - GA tax = rate × GA taxable income.
  - **Built-in years.** 2026 once the lead accepts the sources. 2027: the $70,000 cap is certain and goes in. The rate and standard deduction carry 2026's figures into 2027, with the warning `us.ga_2027_step_undetermined`, until the 1 December 2026 determination is read (decided, §9 Q44). The warning is raised once a run whenever Georgia is anywhere in the plan, at the start or after a move, and the run passes 2026, whether or not the household is in Georgia after 2026.

### 17.11 North Carolina (2026) †
Researched in issue #73, sources read 2026-12-03. **No statute was read**: ncleg.gov refused every request (§0). Everything below is from Department of Revenue publications. The 2026 D-401 is due in January 2027 [S119 Q5].
- **Rate.** A flat **3.99%** for tax years beginning after 2025 [S114; S116, describing G.S. 105-153.7(a); S117 p. 1 "New for 2026"]. One bracket [S120 PDF p. 44]. It was 4.25% for 2025 [S113 p. 7] and 4.5% for 2024 [S114].
- **The 2027 rate is not settled †.** **Decided (§9 Q45):** the pack keeps 2026's 3.99% for 2027 on, and raises the warning `us.nc_rate_after_2026_unsettled`, until S.L. 2023-134 or S.L. 2026-41 is read. Neither reading below is modelled.
  - **As the Department describes S.L. 2023-134** [S115, G.S. 105-153.7(a1); S114]: if General Fund revenue for a listed fiscal year exceeds its trigger, the rate for the next taxable year and after becomes the greater of the prior rate less 0.5 point and 2.49%. The triggers are FY 2025-26 $33.042 billion (for 2027), FY 2026-27 $34.10 billion (2028), FY 2027-28 $34.76 billion (2029), FY 2028-29 $35.75 billion (2030), FY 2029-30 $36.51 billion (2031), FY 2030-31 $38.0 billion (2032), FY 2031-32 $38.5 billion (2033) and FY 2032-33 $39.0 billion (2034). At most three cuts can bite before the 2.49% floor.
  - **What the Department says now.** Further changes "may apply to tax years beginning with 2027 based on certain rate reduction triggers" [S114]. Whether the FY 2025-26 trigger was met, and who certifies it, was not found.
  - **A possible later law.** A search-engine excerpt of a legislature summary says S.L. 2026-41 §44.1 replaced the triggers with fixed rates (3.49% for 2027–2029, 3.24% for 2030–2032, 2.99% from 2033). It could not be opened, so it is **not a source** here. The Department's 2026 notices mention S.L. 2026-41 only for gambling losses [S118; S119].
- **Filing status.** The same as federal [S113 p. 12].
- **Standard deduction.** **$12,750** single and **$25,500** joint [S113 p. 14; S120 PDF p. 45, "for tax years beginning on or after Jan. 1, 2022"]. No personal exemption, and "no additional NC standard deduction amount for taxpayers who are age 65 or older or blind" [S113 p. 14]. Not indexed: the General Assembly "did not enact legislation to increase" it for 2025 [S119 Q15]. The 2026 amount is assumed unchanged, since nothing read changes it (inferred; §9 Q46(c)).
- **Indexing.** None found.
- **Income.**
  - **Starting point.** Federal AGI [S113 p. 12 line 6], under the Code as of **5 July 2025** after S.L. 2026-31 §12.(a) [S118; S119 Q10–Q12]. The federal standard and Schedule 1-A deductions, including the deduction for seniors, are below AGI and do not apply in NC [S113 p. 17; S119 Q14, Q15].
  - **Social Security** is deducted to the extent federally taxable [S113 p. 18, Schedule S line 19; S120 PDF p. 49].
  - **Bailey government retirement benefits †.** Deducted in full to the extent in federal AGI [S113 p. 18, Schedule S line 20; S120 PDF p. 49], when both hold:
    - **The plan.** A defined benefit plan of North Carolina, its local governments, or the federal government, including the military. The State's 401(k) and 457 plans also qualify for someone who "had contributed or contracted to contribute to the plan prior to August 12, 1989".
    - **The service test.** Five or more years of creditable service on **12 August 1989**.
    - **Not covered.** Local government 457 plans, 403(b) plans, and plans of other states; other plans "may or may not be excluded depending on rulings in the Bailey case" [S113 p. 18]. Beneficiaries are covered. No age test and no cap.
  - **Uniformed services retired pay** with 20 years of service, or a medical retirement, is deductible, but not together with Bailey [S113 pp. 18–19, line 21].
  - **Private pensions, IRAs, 401(k), 403(b), other 457 plans and annuities are taxed** as in federal AGI; Schedule S has no other retirement deduction and no age-based one [S113 pp. 18–20]. So early withdrawals and Roth conversions are taxed.
  - **Capital gains** are taxed at the flat rate. This is an inference from the AGI starting point and the single rate; no NC text on gains was read (inferred; §9 Q46(c)).
- **Credits.** No retiree credit was found [S113 pp. 22–23]. Not modelled.
- **Model.**
  - NC taxable income = max(0, federal AGI − taxable Social Security − Bailey amounts − standard deduction).
  - Bailey amounts = the government `DefinedBenefit` of each person with the person fact "Bailey-vested" (`nc_bailey_vested`, default no), which needs the person fact "Receives a government pension" too. **Decided (Orchestrator, 2026-12-04, PR #154):** a person fact, not an entitlement fact, as for the government pension (§17.5): defined benefit streams carry no pack facts, and giving them some is a contract change (R22). A person with both a Bailey-vested and a non-vested government pension is treated as if all of it were vested (§10). The fact set without "Receives a government pension" is a validation problem, `us.bailey_needs_government_pension`: the plan does not run until one of the two facts is changed. The State 401(k) and 457 route is not modelled (§10).
  - Uniformed services retired pay is left out and listed in §10 (decided, §9 Q46(b)).
  - NC tax = 3.99% × NC taxable income.
  - **Built-in years.** 2026 once the lead accepts the Department sources. 2027 on carries 3.99% with the warning (decided, §9 Q45). The warning is raised once a run whenever North Carolina is anywhere in the plan, at the start or after a move, and the run passes 2026, whether or not the household is in North Carolina after 2026.

### 17.12 Michigan: not researched
- **Nothing could be read.** On 2026-12-03 every michigan.gov page and PDF tried (the Treasury tax pages, the 2025 MI-1040 instruction book) returned 403, to curl and to the fetch tool, and legislature.mi.gov refused the connection. No other official copy of MCL 206.30 or 206.51 was found.
- **So no Michigan rule is stated here.** Nothing is taken from memory. Michigan stays under §17.9 (the user's rate) until a Researcher can read the Department of Treasury's 2025 MI-1040 book and Form 4884, the 2026 withholding guide, and MCL 206.30 and 206.51 (§9 Q47). **Decided (§9 Q47):** Michigan stays under §17.9 and is not in the verified set.

### 17.13 New Jersey (2026) †
Researched in issue #73, sources read 2026-12-03. **No statute was read**: the legislature's hosts refused connections (§0). Everything below is from the Division of Taxation. The 2026 NJ-1040 is not published.
- **Rates.** The Division's schedules "2020 and After" [S123; S122, page updated 28 September 2026], identical to the 2025 schedules [S121 p. 63]. No later schedule is listed. N.J.S.A. 54A:2-1 is **NOT CONFIRMED**.

| Rate | Single, over – not over | Joint, over – not over |
|---|---|---|
| 1.4% | $0 – $20,000 | $0 – $20,000 |
| 1.75% | $20,000 – $35,000 | $20,000 – $50,000 |
| 2.45% | — | $50,000 – $70,000 |
| 3.5% | $35,000 – $40,000 | $70,000 – $80,000 |
| 5.525% | $40,000 – $75,000 | $80,000 – $150,000 |
| 6.37% | $75,000 – $500,000 | $150,000 – $500,000 |
| 8.97% | $500,000 – $1,000,000 | $500,000 – $1,000,000 |
| 10.75% | over $1,000,000 | over $1,000,000 |

  - **How it is printed.** "Multiply, then subtract" [S121 p. 63]. Single subtracts $0, $70, $682.50, $1,492.50, $2,126.25, $15,126.25 and $32,926.25. Joint subtracts $0, $70, $420, $1,154.50, $2,775, $4,042.50, $17,042.50 and $34,842.50.
  - **A $0.50 discrepancy.** Every amount agrees with the bands except joint 3.5%, where the arithmetic gives **$1,155.00**, not the printed $1,154.50. **Decided (§9 Q48):** the pack accepts the Division's publications for 2026 and uses the printed $1,154.50, so the tax jumps $0.50 at $70,000. A Verifier should still compute both.
  - **The Tax Table** is used below $100,000 of taxable income [S121 p. 54]. The model uses the schedules at every income.
- **Not indexed.** No indexing found; the schedule has not changed since 2020 [S122; S123].
- **Filing status.** The federal status; a couple filing jointly federally must file jointly in NJ [S121 p. 6].
- **No tax at or below the filing threshold †.** A return is needed only if NJ gross income (line 29, after the retirement exclusions) is more than **$20,000 joint or $10,000 single**; at or below that, the tax lines are skipped [S121 pp. 3, 20, 23]. One dollar above, tax is due on the whole of taxable income: a cliff. That the tax is zero at or below the threshold is **inferred** from "not required to file" (decided, §9 Q58); the Verifier reads N.J.S.A. 54A:2-4.
- **No standard deduction. Exemptions** are subtracted from NJ gross income [S121 lines 6–7, 30–39]:
  - **$1,000** for each filer (self, and spouse on a joint return).
  - **$1,000** more for each filer **65 or older on the last day of the tax year**.
  - Blind, disabled and veteran exemptions are not modelled. No phase-out was found.
  - **Left out (§9 Q59, listed in §10).** The medical expenses deduction (line 31, Worksheet F), the other deductions on lines 31 to 37c, and the $1,500 exemption per other dependant [S121 p. 7, lines 31–38, Worksheet F].
- **Income †.** NJ does **not** start from federal AGI. It taxes categories of income, and a net loss in one category cannot reduce another; there is no carryback or carry-forward [S121 pp. 7–8, 12].
  - **Wages.** Contributions to plans other than a 401(k) (403(b), 457, SEP, TSP) are taxed when earned; IRA contributions are not deductible [S121 p. 8 line 15; S124 p. 8].
  - **Interest and dividends** are taxed. US obligations and NJ municipal bonds are exempt [S121 pp. 7–8].
  - **Gains.** "Net gains or income from disposition of property" is its own category, netted within itself, and a net loss counts as zero [S121 Sch. NJ-DOP]. No special rate.
  - **Rents.** A net loss counts as zero [S121 line 23].
  - **Social Security and railroad retirement are exempt** [S121 p. 8].
  - **Pensions, annuities, 401(k), 403(b) and 457 distributions** are taxed on line 20a; military pensions are exempt [S121 p. 13; S124 pp. 4, 14–15]. Contributions already taxed are recovered tax-free. 401(k) contributions from 1984 on were not taxed unless they exceeded the federal elective deferral limit, so 401(k) withdrawals are fully taxable except for pre-1984 or over-the-limit contributions [S121 pp. 13–14; S124 p. 14].
  - **Traditional IRA.** Contributions were taxed when made, so a withdrawal is taxed only on the share that is earnings or untaxed rollovers: taxable share = (year-end value + the year's withdrawals − unrecovered contributions) ÷ (year-end value + the year's withdrawals) [S121 Worksheet C; S124 pp. 9–11].
  - **Roth IRA.** Qualified distributions are excluded. A conversion is taxed on "any amount from the existing IRA that would be taxable if withdrawn", on line 20a [S121 p. 14; S124 pp. 8–10, 18].
- **Pension exclusion (line 28a) †** [S121 p. 20; S124 pp. 18–21; S125].
  - **Who.** A filer, or a spouse on a joint return, who is **62 or older on the last day of the tax year**, or disabled under Social Security rules.
  - **The income test.** Total income (line 27) of **$150,000 or less**; above that there is none.
  - **What it covers.** Line 20a income (pensions, annuities, IRA withdrawals) of a qualifying person. On a joint return the tier is set by the joint total income, but only a qualifying spouse's income is excluded [S124 p. 21].
  - **Amount** = the lesser of the qualifying line 20a income and:

| Total income (line 27) | Joint | Single |
|---|---|---|
| up to $100,000 | $100,000 | $75,000 |
| $100,001 – $125,000 | 50% of line 20a | 37.5% of line 20a |
| $125,001 – $150,000 | 25% of line 20a | 18.75% of line 20a |
| over $150,000 | none | none |

- **Other retirement income exclusion (line 28b) †** [S121 Worksheet D p. 21; S124 pp. 22–25; S125].
  - **Who.** A filer or spouse 62 or older on the last day of the year, total income $150,000 or less, and earned income (wages and business income, combined if joint) of **$3,000 or less**.
  - **Amount.** The unused part of the pension exclusion: the maximum less the line 28a amount, limited to the qualifying person's income. The maximum is $100,000 joint or $75,000 single up to $100,000 of total income; above that the worksheet and the publication's example use **50% / 37.5%, then 25% / 18.75%, of line 27** [S121 Worksheet D; S124 p. 25: 50% × $114,000 = $57,000], while the line 28a chart uses line 20a. **Decided (§9 Q49):** follow Worksheet D and the $114,000 example (a percentage of line 27). The statute N.J.S.A. 54A:6-15 was not read, and the pack raises the warning `us.nj_exclusion_statute_unread` when this tier applies.
  - The special exclusion for people who can never receive Social Security is not modelled.
- **Credits and relief** not modelled: the property tax deduction or credit, the NJ earned income and child credits, and the Senior Freeze, ANCHOR and Stay NJ programmes [S121; S126].
- **2026 change.** Gains on qualified small business stock are exempt from 2026 (P.L. 2025, c.67) [S126]. Not modelled.
- **Model.** For a joint return, sum both people; for single, one person.
  - *W* = `Earnings` less 401(k) deferrals only. A traditional 401(k) account with the account fact "This is a 403(b) plan" (`is_403b`, default no) keeps its deferrals in *W*; year-to-date deferrals stay in *W* when the person has such an account. **Decided (Orchestrator, 2026-12-04, PR #154).** *I* = `Interest`. *D* = `Dividends`. *G* = max(0, netted `RealisedGain` + taxable `PropertyGain`). *R* = max(0, `Rental`). *P* = `DefinedBenefit` + `Annuity` + `PensionTaxable`, including conversions, at the federal taxable amounts. NJ basis is not tracked: the pack uses federal amounts and raises the warning `us.nj_basis_not_tracked` (decided, §9 Q50(b)). A conversion at 62 or over is excluded by the pension exclusion, as the forms' mechanics allow, with the warning `us.nj_conversion_excluded` (decided, §9 Q50(a)).
  - `StatePension`, `TaxFree`, `PensionTaxFree` and `Windfall` are excluded.
  - Total income *TI* = *W* + *I* + *D* + *G* + *R* + *P* + `Other(..)`.
  - *P_Q* = the part of *P* belonging to people 62 or over on 31 December. Income of a joint account is split 50/50 between its owners (decided, §9 Q51(a)). Gains are netted per return, in one line (decided, §9 Q51(b)).
  - Pension exclusion *PE* = 0 if *TI* > $150,000 or no one is 62+. Otherwise min(*P_Q*, $100,000 J / $75,000 S) if *TI* ≤ $100,000; 0.50 J / 0.375 S × *P_Q* if *TI* ≤ $125,000; else 0.25 J / 0.1875 S × *P_Q*.
  - Other retirement income exclusion *ORIE* = 0 unless *TI* ≤ $150,000, someone is 62+, and *W* ≤ $3,000. Otherwise max(0, *M* − *PE*), limited to the 62+ people's income in *TI* less *PE*. *M* is $100,000 J / $75,000 S if *TI* ≤ $100,000; above that it is 50% J / 37.5% S of *TI* if *TI* ≤ $125,000, and 25% J / 18.75% S of *TI* above that (decided, §9 Q49).
  - NJ gross income *GI* = max(0, *TI* − *PE* − *ORIE*). If *GI* ≤ $20,000 J / $10,000 S, NJ tax = 0.
  - Otherwise NJ taxable income = max(0, *GI* − $1,000 × filers − $1,000 × filers 65+ on 31 December), taxed by the schedule.
  - **Cliffs.** Margins and `next_threshold` must see the steps at *TI* = $100,000, $125,000 and $150,000, at *W* = $3,000, and at the filing threshold.
  - **Age 62.** The exclusions need age 62 on 31 December, the state milestone `us.nj_age_62` (§18; decided, §9 Q51(c)). NJ's treatment of HSAs was not read and is listed in §10 (§9 Q51(d)).

### 17.14 Virginia (2026) †
Researched in issue #73, sources read 2026-12-03. The Code was read on law.lis.virginia.gov. The 2026 Form 760 is not published; the 2026 Form 760ES is.
- **Rates.** Fixed since 1990 [S127 §58.1-320]. **One schedule for every filing status**: Virginia has no separate joint bands. The 2025 schedule [S135 p. 35] and the 2026 760ES [S137 §III] print the same table.

| Rate | Every status, over – not over | Tax at the lower bound |
|---|---|---|
| 2% | $0 – $3,000 | $0 |
| 3% | $3,000 – $5,000 | $60 |
| 5% | $5,000 – $17,000 | $120 |
| 5.75% | over $17,000 | $720 |

  - The tax may come from "either the tax table or the tax rate schedule" [S135 p. 13]. The model uses the schedule.
- **No tax below the filing threshold †.** If Virginia AGI is under **$11,950** single or **$23,900** joint, the tax is zero [S136 line 9; S135 p. 11]. The statute measures the threshold on VAGI **plus** the age deduction [S128 §58.1-321(A)]; the form measures it on VAGI after it, so under the form more retirees owe nothing. **Decided (§9 Q52(a)):** follow the statute. A cliff; not indexed.
- **Filing status.** "In most cases" the federal status [S135 p. 9]. A couple filing jointly federally may still elect separate Virginia tax [S133 §58.1-324(B)].
- **Spouse Tax Adjustment †.** Because the bands are shared, a joint return can cost more than two separate ones. A couple filing jointly "may reduce their tax by up to $259" when both spouses have income and their combined taxable income is over $3,000 [S135 p. 13 line 17; worksheet p. 12]. Its legal basis is the separate-tax election [S133 (B)(2)]; the $259 and the worksheet are the Department's. **Decided (§9 Q52(c)):** the pack uses the formula cap of $257.50 (5.75% × $17,000 − $720); the form prints $259.
- **Starting point.** Federal AGI with Virginia's additions and subtractions [S129 §58.1-322; S128], under the Code as of **31 December 2025** [S134 §58.1-301(B); S138 p. 8].
- **Standard deduction 2026 †.** **$8,750** single and **$17,500** joint, only if the taxpayer did not itemise federally [S132 §58.1-322.03(1)(b)(v); S135 p. 11; S139; S140].
  - **Later years (law).** 2027: **$9,200 / $18,400**. 2028 and 2029: **$9,300 / $18,600**. From 2030: back to **$3,000 / $6,000** [S132 (1)(b)(i), (vi), (vii); S138 p. 9, the 2026 Appropriation Act, HB 30, 2026 Sp. Sess. I, c. 1].
  - The 2025 instructions still say the amounts "sunset after Taxable Year 2026" [S135 pp. 1, 11]; they predate that Act. The statute governs.
- **Personal exemptions.** **$930** per person (one single, two joint), and another **$800** for each person 65 or over [S132 (2)(a)–(b); S135 p. 9; S137 line 4]. For 2025 the age test was "65 or older on or before January 1, 2026" [S135 p. 9]; the 2026 date follows by the same rule (inferred; accepted, §9 Q53(a); the Verifier checks it against the 2026 form when it is published). Not indexed.
- **Age deduction †** [S132 (5); S135 pp. 9–11, worksheet lines 1–15]:
  - **Born on or before 1 January 1939:** $12,000 per person, with no income test.
  - **Born after 1 January 1939 and 65:** $12,000 per person, reduced $1 for each $1 by which "adjusted federal adjusted gross income" exceeds **$50,000** single or **$75,000** married. That figure is federal AGI less taxable Social Security.
  - **Married couples.** Their joint figure is used whether they file jointly or separately. **Decided (§9 Q52(b)):** the deduction is per person, as the statute reads: each spouse's $12,000 is reduced by the full excess. The worksheet differs: it reduces the pooled $24,000 once by the excess and gives each half [S135 p. 10]. A spouse born on or before 1 January 1939 keeps the full $12,000.
  - **Birth dates for 2025:** born on or before 1 January 1961 [S135 pp. 9–10]. For 2026, 1 January 1962 by the same rule (inferred; accepted, §9 Q53(a)).
  - **Not with certain credits.** A person who takes it may not claim the disability income subtraction, the credit for low-income individuals or the Virginia earned income credit; if one spouse claims one of those credits, neither may take the age deduction [S135 p. 9; S131 §58.1-322.02(4)]. The model claims no credits.
- **Indexing.** None. Every figure is a fixed amount in the Code; the standard deduction changes only by statute [S127; S132].
- **Income.**
  - **Social Security** is subtracted to the extent federally taxable [S131 §58.1-322.02(3); S136 line 5].
  - **Pensions, IRAs, 401(k), 403(b), 457 and annuities are taxed** as federally. Virginia has no general retirement exclusion; the subtractions found are narrow (contributions taxed by another state, military benefits up to $40,000 from 2025, Tier 2 railroad benefits) [S131 (11), (18); S135 Sch. ADJ]. Roth conversions, RMDs and early withdrawals are taxed through federal AGI.
  - **Capital gains** are ordinary income. The only gains subtraction is for qualified Virginia technology investments [S131 (24)]; not modelled.
  - **US obligation interest** is subtracted [S131 (1)]; not modelled, since the model does not separate Treasury interest (§10).
- **Credits** not modelled: the credit for low-income individuals and the Virginia earned income credit (its refundable part runs through 2029 [S138 p. 9]).
- **Model.**
  - *S* = taxable Social Security. *X* = federal AGI − *S* (household total on a joint return).
  - Age deduction *AD* = $12,000 × (people born on or before 1 January 1939) + *n* × max(0, $12,000 − max(0, *X* − $50,000 single / $75,000 joint)), where *n* is the number of people born after 1 January 1939 who are 65 by the age date (per person; decided, §9 Q52(b)).
  - VAGI = *X* − *AD*. If VAGI + *AD* (that is, *X*) < $11,950 single or $23,900 joint, VA tax = 0 (decided, §9 Q52(a)).
  - VA taxable income *T* = max(0, VAGI − standard deduction − $930 × people − $800 × people 65+).
  - VA tax = schedule(*T*) − STA.
  - **STA (joint only)** [S135 p. 12]. For each spouse *i*, *L*ᵢ = that spouse's VAGI − ($930 + $800 if 65+). If either *L*ᵢ ≤ 0, STA = 0. Otherwise with *a* = min(*L*₁, *L*₂): STA = min($257.50, max(0, schedule(*T*) − schedule(min(*a*, *T*/2)) − schedule(max(*T* − *a*, *T*/2)))). Each spouse's VAGI follows account ownership, and joint accounts split 50/50 (a model convention, accepted; §9 Q53(c)).
  - **Built-in years.** 2026 and 2027 are fixed by statute; 2028–2029 are known; 2030 reverts.


---

## 18. Milestones (docs/07 §6.1, Appendix C)
Each milestone is per person and carries the day-level date in its label and a citation. Milestones that turn on "by the end of the year" are given at the birthday, with the year rule in the label.

| Code | Date | Hook it must agree with | Source |
|---|---|---|---|
| `us.age_50` | the 50th birthday; catch-ups apply for the **whole calendar year** | `contribute` (§11.1, §11.4, §11.5) | [S40 §414(v)(5); S42 §219(b)(5)(B)] |
| `us.age_55` | the 55th birthday | `access` (Rule of 55, part 1 §4.3); `contribute` (HSA, §11.6, for the whole year) | [S12 §72(t)(2)(A)(v); S44 §223(b)(3)] |
| `us.age_59_half` | 59½ (part 1 §1.2, §9 Q5) | `access` on every retirement account; NY exclusion (§17.5) | [S12 §72(t)(2)(A)(i)] |
| `us.catch_up_60_63` | the 60th birthday; the higher catch-up for the calendar years the person turns 60–63 | `contribute` | [S40 §414(v)(2)(B)(i), (E)] |
| `us.age_60_survivor` | the 60th birthday: earliest widow(er)'s benefit (two people only) | `entitlement_streams` | [S56 §416(l)(2)] |
| `us.ss_earliest` | the earliest age, 62, by the 1 January rule (§12.2); the first month is §9 Q23 | `entitlement_streams` | [S56 §416(l)(2); S57] |
| `us.medicare_65` | the 65th birthday | `contribute` (HSA stops), the Part B notice (§16.1), HSA access (part 1 §4.1), IRMAA (§16.2) | [S59 §426(a); S44 §223(b)(7)] |
| `us.full_retirement_age` | the §12.2 table, by year of birth | `entitlement_streams` (no reduction from this month) | [S56 §416(l); S57] |
| `us.ss_age_70` | the 70th birthday: credits stop | `entitlement_streams` | [S54 §402(w)(2)(A)] |
| `us.nj_age_62` | the 62nd birthday; the New Jersey retirement income exclusions turn on age 62 on the last day of the tax year, so they apply for the whole calendar year | the state `tax` (§17.13) | [S121 p. 20; S124 pp. 18–25] |
| `us.rmd_start` | January of the first distribution calendar year: the year of the applicable age in the §5.1 table (73 for births 1951–1959, 75 for 1960 or later; 1959 carries a warning, §9 Q1) | `required_withdrawals` | [S14 §401(a)(9)(C)(v); S22] |

`us.age_55`, `us.age_60_survivor`, `us.ss_age_70` and `us.nj_age_62` are not in Appendix B. They are added because the pack test needs a milestone for every age at which a hook changes. The lead decided to add them (§9 Q34, Q51).

---

## 19. Scheduled changes and proposals found in part 2

**Law on 2026-12-03** (adds to part 1's list):

| From | Figure or rule | Value | Source | Note |
|---|---|---|---|---|
| 2027 | 2027 retirement plan limits | §11 tables | [S35] | a known year, not a scheduled change |
| 2027 | HSA limits | §11.6 | [S37] | known year |
| 2027 | the Roth catch-up final regulations apply | §11.1 | [S38] | 2026 runs on good faith; no figure changes |
| 2027 | Part B premium and IRMAA tiers | §16 | [S61] | known year |
| 2027–2032 | New York rates and supplemental tax (d-6) | §17.5 | [S68 §601(a)(1)(B)(viii), (c)(1)(B)(viii), (d-6); S71] | known years in the statute |
| 2033 | New York tables: top rate 8.82%; the 9.65%, 10.3% and 10.9% bands end | §17.5 | [S68 §601(a)(1)(B)(ix), (c)(1)(B)(ix)] | a scheduled change; read verbatim (#73) |
| 2033 | New York supplemental tax (d-7): no $25,000,000 rule | §17.5 | [S68 §601(d-7)] | a scheduled change |
| 2026 | New York tips subtraction, up to $25,000 | §17.5 | [S69 §612(c)(48)] | law; not modelled |
| 2029 | The seniors deduction ends | §3.6 | [S8 §151(d)(5)(C)(i)] | a scheduled change to zero (§9 Q2) |
| 2026 | The 400% ACA ceiling returns | §15.2 | [S52] | already in force for 2026 |

**Found in the state research (#73).**

| From | Figure or rule | Value | Source | Note |
|---|---|---|---|---|
| 2026 | Georgia rate; standard deduction | 4.99%; $30,000 joint / $15,000 single | [S101; S103] | law, for the whole of 2026 |
| 2027 | Georgia retirement income exclusion at 65+ | $70,000 per person (62–64 stays $35,000) | [S101 §48-7-27(a)(5)(A)(xiv)] | law, **no condition** |
| 2027 | Georgia rate; standard deduction | 4.865%; $30,750 / $15,375 | [S101 §2-1, §2-3] | **conditional** on the 1 December tests; not known. The pack carries 2026's figures with `us.ga_2027_step_undetermined` (§9 Q44) |
| 2028–2034 | Georgia rate and standard deduction | −0.125 point and +$750 / +$375 a year, to 3.99% and $36,000 / $18,000 | [S101] | conditional; each delay moves the rest a year |
| 2027 | Georgia military retirement exclusion | changed | [S110] | law; not modelled |
| 2026 | North Carolina rate | 3.99% | [S114; S116; S117] | law (as the Department describes it) |
| 2027 | North Carolina rate | 3.49% if FY 2025-26 revenue exceeded $33.042 billion, otherwise 3.99%; or a fixed schedule if S.L. 2026-41 replaced the triggers | [S115; S114] | **not settled.** The pack keeps 3.99% with `us.nc_rate_after_2026_unsettled`; neither reading is modelled (§9 Q45) |
| 2028–2034 | North Carolina rate | −0.5 point per trigger met, floor 2.49% (S.L. 2023-134 as described) | [S115] | conditional; may be superseded; not modelled (§9 Q45) |
| 2026 | New Jersey: gains on qualified small business stock exempt | exempt | [S126] | law; not modelled |
| 2027 | Virginia standard deduction | $9,200 single / $18,400 joint | [S132 (1)(b)(vi); S138 p. 9] | law |
| 2028 | Virginia standard deduction | $9,300 / $18,600 (2028–2029) | [S132 (1)(b)(vii)] | law |
| 2030 | Virginia standard deduction | $3,000 / $6,000 | [S132 (1)(b)(i)] | law (the temporary amounts end) |
| 2030 | Virginia refundable earned income credit ends | — | [S138 p. 9] | not modelled |

No scheduled change was found for New Jersey's rates or exclusions, or Virginia's rates and exemptions; none of them is indexed. Georgia and Virginia figures are fixed amounts; North Carolina's standard deduction is too.

**Indexed figures in part 2.** The rules the pack applies are below.
- **Plan and IRA limits.** Each year's figure, from the IRS notice. The figures timeline carries the latest year forward with inflation, rounded as the statute says. The rounding rules were not read for each limit; the Verifier confirms them (§9 Q20).
- **HSA.** The same. The $1,000 catch-up is fixed by statute [S44 §223(b)(3)(B)].
- **Not indexed.** The §86 thresholds [S47] and the §121 exclusion [S48] are fixed in the statute. The §1211 $3,000 is fixed too [S49].
- **Census population.** It isn't a figure the pack uses.

**Proposed, not law** (not scheduled changes):
- the 2028 **Washington income tax**: 9.9% of Washington base income above a $1,000,000 standard deduction (spouses share one) [S82 p. 11: ESSB 6346, Ch. 238, Laws of 2026, "the income tax only applies to income earned in 2028 … and thereafter"]. It is a proposal until it is in force, so it is not a `ScheduledChange` and the pack doesn't model it. Whether it faces a referendum or a court challenge was not checked, and the definition of Washington base income was not read (§17.3, §9 Q28);
- an extension of the enhanced ACA credit (H.R. 1834, House-passed 8 January 2026; §15.2, §9 Q26);
- any Social Security benefit cut (§12.8);
- part 1's list.

---

## 20. Default assumptions for a new plan (docs/07 §19 q12)

Issue #593, the US counterpart of the UK's #394 (uk.md §21). docs/07 §11.8 and §19 q12 say a new plan starts from cited defaults, each shown beside its input with its source, which the user can change; an assumption with no citable source has no default. `describe-pack us` returned `"defaults": {"returns": {}, "volatility": {}}` and `"life_expectancy": []` on main at c08225a (run 2026-12-21). So a US plan had no inflation, which stops Monte Carlo (`assumption_not_entered`), and a US couple had no survivor share, which stops every run (docs/07 §11.8).

Researched 2026-12-21 by the Rule Researcher. The lead decided Q63–Q66 on 2026-12-21 (§9). Each subsection ends with the proposal, and the decision is recorded beside it and in §20.5.

**What this section is, and is not.**
- These are figures that a public body publishes for a purpose of its own: a policy goal, the trust fund projections, a poverty measure. They are **not** recommendations, and RetireCraft does not say that any of them is right for a household (R17). The form says what each figure is and where it comes from, and nothing more.
- Every figure is taken from the cited publication, not chosen by whoever writes the code (R21). Where a figure is our own arithmetic on published numbers, this section says so. Where no source gives a figure, there is no default, and this section says so.
- All sources are US federal works, so they are in the public domain. Nothing is quoted, and no `ATTRIBUTION.md` row is needed (see Conventions).
- All sources in §20 and §21 were read on 2026-12-21.

### 20.1 What each field means in RetireCraft
The fields are the same as the UK's (uk.md §21.1; `crates/core/src/model/assumptions.rs`; docs/07 §7.5, §7.7):
- `inflation` is one yearly rate for every year of the plan.
  - In the US pack it also drives the Social Security COLA (the default `GrowthRule::Inflation`, §12.5).
  - It is also the rate at which the figures timeline carries the latest year's indexed limits forward (§19).
- `returns` is, for each of the five tiers, a **nominal arithmetic mean** yearly return, **before fees**.
- `volatility` is the standard deviation of a tier's yearly return.
- `correlation` is one value for every pair of tiers.
- `survivor_expense_factor` is the share of the household's spending that continues after the first death of a couple (uk.md §21.7).

### 20.2 Inflation: the sources found
- **The Federal Reserve's longer-run goal** [S146].
  - The FOMC judges that inflation of **2 percent**, measured by the annual change in the price index for **personal consumption expenditures (PCE)**, is most consistent over the longer run with its mandate.
  - The statement was adopted effective 24 January 2012 and reaffirmed effective 27 January 2026.
  - This is the US counterpart of the Bank of England's target (uk.md §21.2): a policy goal, not a forecast.
- **The Social Security Trustees' intermediate CPI assumption** [S145].
  - The assumed ultimate annual rate of change in the CPI is **2.40%** under the intermediate assumptions. The low-cost and high-cost assumptions use 3.00% and 1.80%. These are unchanged from the 2025 report [S145 p. 113].
  - The intermediate path reaches the ultimate rate in 2028 [S145 p. 113]. Table V.B1 gives **2.62% for 2026, 2.46% for 2027, and 2.40% from 2028** through 2100 [S145 p. 118].
  - The report's "CPI" is the **CPI-W**, the index the law uses for the Social Security COLA [S145 p. 113; Table II.C1, p. 12, which gives 2.4%].
  - The intermediate assumptions are the Trustees' best estimates [S145 p. 111].
- **Not used.**
  - CBO's Budget and Economic Outlook: 2026 to 2036 (cbo.gov) returned HTTP 403 on 2026-12-21, so no CBO figure is cited. It would have been the counterpart of the OBR forecast that the UK keeps as context.
  - The BLS publishes the CPI's history but no forecast, so it gives no default.

**Which parallels the UK choice.** The UK default is the Bank of England's target, 2.0% on CPI (uk.md §21.6 decision 2). It is a policy target, and three other UK sources give the same figure. The US has two candidates, and they differ.
- **Fed 2% (PCE).** This is the closest in kind to the UK choice: a central bank's policy goal.
  - It is measured on **PCE**, not on a CPI. The COLA is indexed to the CPI-W [S145 p. 113], not to PCE.
  - The Trustees assume that the CPI-W runs 0.35 points a year above the GDP price index from 2028 [S145 p. 114]. That difference is not the CPI-PCE gap, and no source read gives the CPI-PCE gap, so it is not stated here.
- **Trustees 2.4% (CPI-W).** This is an official body's long-range assumption for the index that drives the COLA, which this field also drives (§12.5).
  - It is a projection assumption, not a target, and it is higher than the Fed's goal.
  - In the UK the policy target and the projection assumptions agreed at 2.0% (uk.md §21.3). In the US they do not, so either choice leaves the other figure as context.

**Proposed: 2.4%, the Trustees' intermediate ultimate CPI-W assumption [S145 pp. 12, 113].** This is a recommendation to the lead, not a decision (§9 Q63).
- It measures the index the US pack applies the inflation path to: the COLA (§12.5) and, through the figures timeline, the indexed limits (§19).
- Applied to a PCE goal, those indexes would rise more slowly than the Trustees assume.
- **Considered alternative:** 2.0%, the Fed's longer-run goal [S146], which mirrors the UK's choice of a central bank target most closely.
- **Caveat for either figure:** the Trustees' path is above 2.40% in 2026 and 2027 [S145 p. 118]. One flat rate cannot follow that path; a stress test with an inflation override can (docs/07 §7.5).

### 20.3 Returns and volatility: the sources found
- **The Trustees' interest rate on new trust fund securities** [S145 pp. 12, 123, 124].
  - The rate is for special US Government obligations issuable to the trust funds. The nominal rate is the average of their rates in each of the 12 months of the year [S145 p. 123].
  - Under the intermediate assumptions, the **real** rate averages 1.7% from 2025 to 2035 and reaches its ultimate **2.3%** in 2043 (Table II.C1 gives 2.3% for 2044 and later). The **nominal** rate reaches its ultimate **4.7%** in 2042 [S145 p. 123].
  - In Table V.B2 the intermediate nominal rate is 4.2% for 2026, 4.1% from 2027 to 2035, 4.6% in 2040, and 4.7% from 2045 [S145 p. 125]. The low-cost and high-cost ultimate nominal rates are 5.8% and 3.6% [S145 p. 123].
  - **What it measures:** the yield on US Treasury obligations issued to the trust funds. It is a government bond rate with no default risk. It is not the return on a mixed portfolio, and the report gives no rate for equities or corporate bonds.
- **The Department of Labor's lifetime income illustrations** [S148 29 CFR 2520.105-3].
  - A defined contribution plan's benefit statement shows the **current** account balance as a lifetime income stream [S148 (b)(2)–(4)].
  - It converts the balance using the 10-year constant maturity Treasury yield and the §417(e)(3)(B) mortality table [S148 (c)(3)].
  - It **projects no future balance** and prescribes no rate of return, inflation rate or volatility. So the US counterpart of the UK's regulated projections (COBS 13, TM1) gives no return figure.
- **Not found.** No figure for the expected return on equities, bonds or a balanced portfolio, for volatility, or for correlation was found in [S145], [S146] or [S148].
  - The SSA Office of the Chief Actuary's own pages (ssa.gov) refused every request on 2026-12-21 (HTTP 403), as they did on 2026-12-02 and 2026-12-03 (§0). Its memoranda were not searched.
  - CBO returned 403 too.
  - No other federal publication giving such a figure was found.

**How the figures map onto RetireCraft.**
- **No US source gives a `moderate` rate.** The UK's 5% rests on the FCA's projection rules and its review of a balanced portfolio (uk.md §21.2, §21.4). No US rule or official review found plays that part.
- **The Trustees' rate is a bond rate.** Mapping it to `very_conservative` would be our reading (as uk.md §21.4 says of the FCA's 5% on `moderate`). No source says what a RetireCraft tier holds.
- **A long-range rate.** The 4.7% is the intermediate ultimate, reached in 2042. The rates for 2026 to 2035 are lower: 4.1% to 4.2% [S145 p. 125].
- **No fee.** It is a yield with no fee. A fund holding Treasuries charges a fee, and RetireCraft's returns are before fees (docs/07 §7.7), so the form would ask for the fee as the UK form does (uk.md §21.6 decision 5).

**Proposed** (a recommendation, §9 Q64):
1. *(Replaced by §22 (#614).)* `returns.moderate`, `aggressive`, `very_aggressive` and `conservative`: **no default**. No primary source gives a figure. The user enters each.
2. `returns.very_conservative`: the lead chooses either **no default**, or **4.7%**, the Trustees' intermediate ultimate nominal rate on new trust fund securities [S145 p. 123], labelled as a Treasury rate.
3. *(Replaced by §22 (#614).)* `volatility` (every tier) and `correlation`: **no default**, as in the UK (uk.md §21.5). The plan runs the single projection, and Monte Carlo waits until they are entered; the form says so (AGENTS.md rule 15).
4. **For the Implementer to check.** With no return default for a tier, a plan's accounts in that tier have no return entered. Check what Create's later steps and `project` do then, and that they say so (#593 asks for this check).

### 20.4 The survivor spending share
**What the field is**, as in uk.md §21.7: the share of the household's spending that continues after the first death of a couple. A higher share is the cautious direction.

**What the US pack already models, and what it does not.**
- The Social Security widow(er)'s benefit (§12.6) is on the **income** side: after a death, the survivor receives the larger of their own benefit and the widow(er)'s benefit.
- A pension's survivor percentage is income too.
- Neither says how much the household **spends** after a death, so they don't answer this field. The concept is the same as the UK's; only the source differs.

**The sources found.**
- **Census Bureau, Supplemental Poverty Measure (SPM)** [S149 §4.2.1, p. 10].
  - The SPM adjusts its thresholds for family size with a three-parameter equivalence scale. For one and two adults the scale is the square root of the number of adults, and it is set to **1.41** for two adults.
  - So one adult has 1 / 1.41 = **0.709** of a couple's need. That is **our division** of the published scale, as uk.md §21.7 divides the Retirement Living Standards figures.
  - The interagency technical working group's (ITWG) guidelines for the SPM say this scale is to be used [S149 §4.2.1].
- **Census Bureau, official poverty thresholds for 2025** [S150]. These are thresholds by family size, and for one and two people they vary with whether the householder is 65 or over:

  | | One person | Two people, no children | One person as a share of two (our division) |
  |---|---|---|---|
  | Householder 65 and over | $15,440 | $19,460 | 0.793 |
  | Householder under 65 | $16,749 | $21,558 | 0.777 |

  - The official measure adjusts its thresholds for family size, the number of children and adults, and whether the householder is 65 or over [S149 §4.2.1, footnote 21].
  - How the thresholds were built was not read, so this section makes no claim about why the ratio for those 65 and over is higher.
- **Not used.**
  - HHS poverty guidelines and the Federal Register are not on the source list (§0).
  - BLS Consumer Expenditure Survey tables compare different households, not the same household before and after a death (uk.md §21.7 sets aside ONS Family Spending for the same reason). They were not searched.
  - The DOL illustrations assume a 100% survivor annuity [S148 (c)(2)(ii)]. That is a payout form for the illustration, not a spending share.

**What the figures do and don't measure.**
- Like the UK figures, both compare one person with a couple at the **same standard of living**. Neither measures what widowed people actually spend.
- Neither source publishes a share directly. Each share above is our division of two published figures, unlike the UK default, which HBAI publishes as it stands (uk.md §21.7).
- The cited shares run from 0.71 to 0.79, against the UK's 0.67.

**Proposed: 0.71, from the SPM's two-adult scale of 1.41 [S149 §4.2.1].** This is a recommendation (§9 Q65).
- It is the equivalence scale in the Census Bureau's poverty measure, and it is a convention rather than a figure for one survey year. That parallels the UK choice of HBAI's scale.
- The arithmetic, 1 / 1.41 rounded to two places, can be checked by reading.
- **Considered alternative:** 0.79, the official thresholds' ratio for a householder 65 or over [S150]. It is more cautious and specific to older households, but the thresholds change every year.
- **Keeping it current:** the yearly figures procedure checks that the SPM technical documentation still sets the two-adult scale at 1.41 (R4).
- **Source note (draft).** "71%: one adult's share of a couple's needs, in the equivalence scale of the Census Bureau's Supplemental Poverty Measure (two adults count 1.41 times one)."

### 20.5 Summary of the proposals

| Field | Proposed default | Source | What the figure measures | Status |
|---|---|---|---|---|
| `inflation` | **2.4%** (alternative 2.0%) | Trustees 2026, intermediate ultimate CPI-W [S145 pp. 12, 113] (alternative: FOMC longer-run goal, PCE [S146]) | a long-range projection assumption for the CPI-W (alternative: a policy goal on PCE) | decided 2026-12-21: 2.4% (§9 Q63) |
| `returns.very_conservative` | **none**, or **4.7%** | Trustees 2026, intermediate ultimate nominal rate on new trust fund securities [S145 p. 123] | a Treasury yield; no default risk, no fee | decided 2026-12-21: 4.7% on `very_conservative` only; the other tiers' returns are #614 (§9 Q64) |
| every other tier's return | **none** (replaced by §22, #614) | no primary source gives one (§20.3) | — | the user enters each |
| `volatility`, `correlation` | **none** (replaced by §22, #614) | no primary source gives one (§20.3) | — | the user enters them |
| `survivor_expense_factor` | **0.71** (alternative 0.79) | Census SPM three-parameter scale [S149 §4.2.1] (alternative: Census 2025 thresholds [S150]) | one adult's need as a share of a couple's at the same standard of living; our division | decided 2026-12-21: 0.71 (§9 Q65) |
| life expectancy | §21 | NCHS United States Life Tables, 2024 [S147] | a period average age at death | decided 2026-12-21: NCHS 2024 Table 1, period, now; SSA cohort tables later (#611) (§9 Q66) |

These are figures data under the yearly figures procedure, like the UK's (R4; `crates/juris-uk/src/defaults.rs`).

---

## 21. Life expectancy default for a new plan (docs/07 §11.8)

Issue #593, the US counterpart of uk.md §22. The field is `PersonPolicy.life_expectancy_age`, a whole age. The plan funds the person up to the month they reach it (uk.md §22.1).

**What the figures are, and are not (R17).** Each figure is an average for the US population at one age under the death rates of one year. It is not a prediction for any person and not advice, and the user can change it to anything.

### 21.1 The sources found
- **The Trustees' cohort life expectancy** [S145 Table V.A5, p. 110].
  - It is cohort life expectancy, by sex, **at birth and at 65 only**, under each set of assumptions.
  - At 65, the rows are each calendar year to 2025 and then every five years: for example, intermediate males 19.1 and females 21.7 for those reaching 65 in 2025, and 19.5 and 22.0 in 2030.
  - So it gives no figure for a person aged 55 or 70, and none for 2026.
- **The Trustees' period life expectancy** [S145 Table V.A4, p. 109]. This is also at birth and at 65 only. At 65 in 2024 it gives males 18.3 and females 20.8, estimated from preliminary data.
- **SSA's full cohort and period life tables**, by single year of age, are published by the Office of the Chief Actuary on ssa.gov. **Not read:** ssa.gov refused every request on 2026-12-21 (HTTP 403). The Trustees Report itself was read from its House Document copy on govinfo.gov [S145].
- **NCHS, United States Life Tables, 2024** [S147].
  - These are complete **period** life tables based on 2024 death rates, by single year of age from 0 to "100 and over".
  - Table 1 is for the **total population**; Tables 2 and 3 are for males and females. Each is also published as a spreadsheet, and the figures below were read from them at full precision.
  - At 65, Tables 2 and 3 give 18.36 (males) and 20.83 (females). These agree with the Trustees' 18.3 and 20.8 for 2024 [S145 Table V.A4].

### 21.2 Period or cohort, and sex
- **Period, not cohort.** The UK default uses ONS **cohort** figures (uk.md §22.2).
  - The only US cohort figures that could be read are the Trustees' at 65, and only for the listed years [S145 Table V.A5].
  - A period figure assumes no future fall in death rates, so it is lower than the cohort figure [S145 p. 108]. At 65, the NCHS 2024 period figure is 0.7 to 0.9 year below the Trustees' cohort figure for those reaching 65 in 2025 (males 18.36 against 19.1; females 20.83 against 21.7).
  - A shorter life needs less money, so a period default **flatters the plan** by about that much.
- **A published sex-free figure exists.** Unlike ONS (uk.md §22.4), NCHS publishes a total-population table [S147 Table 1].
  - Using it needs no blend of ours, which suits R21.
  - The UK's method, a simple average of the male and female tables, gives nearly the same ages (below).
  - Either way, nothing about sex is asked or stored (uk.md §22.7 decision 2).

### 21.3 The figures
The lookup is the UK's: x = figures year − birth year, and the default is x + eₓ, rounded to the nearest whole year with an exact half rounding up (uk.md §22.7). For the figures year 2026, from [S147] Tables 1–3:

| Age in 2026 (born) | Total x + eₓ (Table 1) | Male x + eₓ (Table 2) | Female x + eₓ (Table 3) | Simple average of male and female | Default from Table 1 | Default from the average |
|---|---|---|---|---|---|---|
| 36 (1990) | 80.67 | 78.63 | 82.69 | 80.66 | 81 | 81 |
| 55 (1971) | 82.69 | 81.07 | 84.23 | 82.65 | 83 | 83 |
| 60 (1966) | 83.55 | 82.07 | 84.92 | 83.50 | 84 | 83 |
| 64 (1962) | 84.42 | 83.08 | 85.63 | 84.36 | 84 | 84 |
| 65 (1961) | 84.66 | 83.36 | 85.83 | 84.60 | 85 | 85 |
| 70 (1956) | 85.98 | 84.88 | 86.93 | 85.91 | 86 | 86 |
| 75 (1951) | 87.51 | 86.60 | 88.24 | 87.42 | 88 | 87 |

- The x + eₓ values are our addition to the published eₓ, as in uk.md §22.3.
- From age 18 to 100 in Table 1, only age 75 (87.51) is within 0.02 of a half, so a new edition could move it by a year.
- **Limits.** The last row is "100 and over", so a person over 100 has no figure.
- **The calendar year doesn't matter.** A period table has no calendar-year column. The same table serves every figures year until NCHS publishes the next one. NCHS publishes one a year: its life tables page lists an edition for each data year back to 1996, the latest for 2024 [S147]. The page was last reviewed on 25 August 2026; the report's own publication date could not be read, because the report's PDF refused automated fetches.

### 21.4 Shipping it, and keeping it current
- **Size.** One eₓ column for ages 18 to 100 is 83 values; with males and females it is 249.
- **Licence.** NCHS tables are US federal works, so they need no `ATTRIBUTION.md` row.
- **Keeping it current.** The yearly figures procedure checks the NCHS life tables page for a new edition and replaces the column when one appears (R4). The form shows the edition, "NCHS United States Life Tables, 2024 (period)".

**Proposed** (a recommendation, §9 Q66):
- **NCHS 2024, Table 1 (total population)** [S147]: x + eₓ, rounded to the nearest whole year, with an exact half rounding up. It is published as it stands, so the default involves no blend of ours.
- **The form says it is a period figure.** It assumes today's death rates, so it is likely to be shorter than a cohort figure.
- **Considered alternatives:**
  - the simple average of Tables 2 and 3, the UK's method (uk.md §22.7);
  - SSA's cohort tables, which are the closer match to the UK's cohort basis, once someone can fetch them from ssa.gov. That would need the lead or someone with a browser, since automated requests are refused (§9 Q66).

---

## 7. How this spec maps onto Appendix E

| Case | Expressible? | Note |
|---|---|---|
| 9. A Roth conversion to a bracket, tax paid from a chosen account | Yes | `FillTarget { target: us.top_of_12, person: None }` under joint filing (target scope `Household`). `target_room` is the room in **ordinary** taxable income below the top of the 12% band. That room is top − (*TI* − *A*) from §3.5, not top − *TI*, because preferential income sits above it. Converting into that room can also push gains from 0% to 15% when *Z* is below the band top. The "extra tax" line will show it (§3.5); `us.gains_zero_top` (§15.1) is the target that avoids it. `characterise_conversion` → `PensionTaxable`; no penalty (§5.4). The conversion also raises provisional income (§12.7), IRMAA MAGI two years on (§16.2) and state tax (§17). The margins and warnings show each. Trial calls leave no trace: the pack writes state only through effects |
| 10. A required withdrawal in the first period | Yes | §5.3. The full year's amount, also in a stub (§9 Q12) |
| 11. A move between states | Yes | `PeriodCtx::region` changes at the move. The region at the end of a period applies to the whole period (docs/07 §7.7). `tax` adds the state line for that region (§17.2). Part-year residence and source-state taxation are not modelled (§10). A move into Ohio before its 2026 figures are published, or into a state outside the verified set, uses the user's rate with a warning (§17.8, §17.9). A move into or out of Washington changes only the capital gains line (§17.3.1) |
| 12. A stub first period with and without year-to-date facts | Yes for federal and state income tax (§3.8, §17.2); the RMD is not prorated (§5.3) | Year-to-date distributions must reduce the period-0 RMD. Year-to-date contributions reduce the contribution room (§11.8). Without year-to-date facts, the IRMAA and ACA warnings are not raised for the stub year (§15.3, §16.2) |
| 6 (with the US pack). Death with a surviving partner | Yes, with a warning under 59½ | §6.2, §6.3. The survivor's Social Security stream (§12.6) uses `AtDeath` boundaries fixed for the run. The §121 survivor rule needs the death year in state (§13.2) |
| 14. A mortgage cleared from a lump sum, then higher contributions | Yes | `contribute` applies §11 to the raised contribution |
| 16. Part-time work from 60 | Yes | The employer's share follows scaled earnings. §11.3 caps it at §401(a)(17). Catch-ups use the year rule (§11.1) |
| 17. Downsizing a jointly owned main home | Yes | `property_sale` with `MainHome`. The §121 facts are inputs (§13.2), so under joint filing with both tests met the first $500,000 is excluded. The rest is `PropertyGain` per owner |
| 18. A second property sold at a gain | Yes | §13.3: `PropertyGain` per owner by share, long-term. Recapture not modelled. NIIT applies (§3.7) |
| 19. A milestone as an anchor | Yes | `us.full_retirement_age` (§18) agrees with the first unreduced month of `us.social_security` (§12.2) when claimed at full retirement age |

---

## 8. Where the §6 traits seem unable to express a rule

Checked against the traits and types as coded in `crates/core/src/juris.rs`, `income.rs`, `solve.rs` and `model/`, on 2026-12-02 (part 1) and 2026-12-03 (part 2), not only against docs/07.

- **U1. An additional tax on only part of a withdrawal.**
  - **The mismatch.** `Access::Penalised { rate }` is one rate on the gross amount, applied by the solver (`solve.rs` `penalty_rate`). §72(t) charges 10% of the part **includible in gross income** [S12 §72(t)(1)]. For a traditional account with no basis the two agree.
  - **Roth accounts.** For a Roth IRA or Roth 401(k) before 59½, the includible part is zero until the contribution basis is used up, and then it is the whole excess [S17 §408A(d)(4)(B)]. So the share depends on the amount drawn, which `access` doesn't see.
  - **HSA.** Its 20% is on the includible part too [S19 §223(f)(4)].
  - **Options.**
    - (a) Let `IncomeParts` carry an additional-tax amount, or a part with a dedicated `Character` the core charges at a rate rather than taxing.
    - (b) Let `access` return a rate together with a tax-free allowance for the period ("the first $B is penalty-free").
    - (c) At 1.0, treat a Roth account before 59½ as `Closed` beyond its tracked basis. That understates access but never understates tax, and it is listed.
- **U2. No medical tag on spending.** An HSA withdrawal's tax depends on whether it pays qualified medical expenses [S19 §223(f)(1)–(2)], and spending carries no such tag (§4.2). Not a trait change: the lead accepted the eelozano assumption (§9 Q9).
- **U3. Qualified and ordinary dividends share one `Character`.** This is expressible without a seam change. `characterise_growth` can return the non-qualified share as `Character::Other("us.ordinary_dividends")`, which income.rs allows as a pack character, from a fact on the account. Not needed at 1.0: every dividend is qualified, with no new account field (§9 Q11).
- **U4. Short-term gains.** `RealisedGain` carries no holding period. A limitation, not a trait change (§10).
- **U5. The separation that the Rule of 55 and the plan RBD look at is per employer.**
  - **The model.** It has one retirement month per person (`PersonPolicy::retirement`), which `prepare` can read. That is expressible as an approximation.
  - **Optional fix.** A per-account "separated from this employer" date would be pack data on the account. The lead decided against it at 1.0 (§9 Q13).
  - **Part 2 uses the same approximation** for "wages from the employer sponsoring the plan" (Roth catch-up, §11.1), for one employer's 415(c) limit (§11.2), and for PA's "retired from service" (§17.6).
- **U6. Filing status has no field in `SurvivorChanges`.** It goes through `effects` into pack state, which the trait's doc comment allows. Expressible. Noted so that the pack's state view shows it ("filing status: single from 2031").
- **U7. Inherited accounts as a beneficiary.** Expressible later with `Succession::Retitle` to an inherited kind, as the UK's `uk.beneficiary_drawdown` does. Not needed at 1.0: the lead accepted §6.3 (§9 Q16).
- **U8. A contribution can't be sent to a different account (part 2).**
  - **What the request allows.** `ContributionRequest` names one account, and `ContributionResult` returns `to_pot` and `refused` for that same account.
  - **The Roth catch-up rule needs more.** The catch-up part of a high earner's pre-tax request must go to their designated Roth account (§11.1).
  - **So does the employer.** An employer amount requested on a Roth 401(k) must land pre-tax (§11.3).
  - **Options.**
    - (a) Let `ContributionResult` carry a list of (account, amount) landings, so the pack can split a request.
    - (b) Let `contribute` return an effect, so that the core then adds a contribution to a named account.
    - (c) At 1.0, refuse the part that belongs elsewhere with `us.roth_catch_up_required` or `us.employer_to_pre_tax`, and let the user add the matching contribution. Nothing is lost silently, but the user does the routing. (c) needs no seam change.
- **U9. Limits that turn on the year's AGI are tested before the year's withdrawals (part 2).**
  - **The rules.** The IRA deduction and Roth IRA phase-outs (§11.4) depend on the year's AGI.
  - **The timing.** `contribute` runs at step 2, before withdrawals and conversions are settled.
  - **Workaround.** `end_period` sees the settled income (C9) and can warn, but it can't unwind a contribution.
  - **Status.** Expressible as a warning (§9 Q21). Exact treatment would need a re-run of step 2 after settle, which docs/07 rules out for speed.
- **U10. `FederalMaximum` has no core rule (part 2).**
  - **The gap.** `ContributionRule` has `PercentOfEarnings` and `FlatAmount` only. "As much as the law allows" (§11.8) needs either a rule variant the core passes through, or pack data on `AccountPolicy` that `contribute` reads to **raise** a request.
  - **`contribute` can't raise a request.** `ContributionResult` has no field for "more than asked". `to_pot` could exceed the request, but `cost_to_member` would then not match what the core deducted from cash.
  - **Options.**
    - (a) Add `ContributionRule::PackMaximum` (country-neutral: "the most the pack allows"). The core asks the pack for the amount before step 2.
    - (b) The user enters a flat amount at or above any limit with the pack flag, and the pack caps it. `refused` then reports a large, meaningless excess, which the pack suppresses for flagged accounts.
  - **Recommendation.** (a) is the clean one, and it is a seam change (R22).

---

## 9. Open legal questions for the lead

**From part 1** (unchanged except Q14):
- **Q1. RMD age for people born in 1959 †.**
  - **The conflict.** The statute's two clauses both describe them (73 and 75) [S14 §401(a)(9)(C)(v)]. The final regulation reserves the paragraph [S22 (b)(2)(v)]. No enacted fix was found.
  - **The choice.** 73 is the earlier age (safe for a penalty, worse for tax deferral); 75 is the later.
  - **Question.** Which does the pack use, and with what warning?
  - **Decided (lead, 2026-12-03):** 73. The final regulation reserves the paragraph, and 73 is the reading the IRS proposed regulations of July 2024 take. The pack raises the warning `us.rmd_age_1959_unsettled` on any 1959 birth. The Verifier confirms the proposed-regulation text; if it is not 73 there, this returns to the lead (§5.1).
- **Q2. The deduction for seniors (2025–2028).** Law [S8]. The Researcher advises modelling it, with a scheduled change to zero from 2029 (§3.6). Model or list?
  - **Decided (lead, 2026-12-03):** Model it, with a `ScheduledChange` to zero from 2029 (§3.6).
- **Q3. The net investment income tax.** Law, permanent, fixed thresholds [S11]. The Researcher advises modelling it (§3.7). Model or list?
  - **Decided (lead, 2026-12-03):** Model it (§3.7).
- **Q4. Is 2027 a built-in year now?**
  - The figures are published [S2; S3; S4], but the irs.gov PDF of Rev. Proc. 2026-35 still says "as in effect on [Release Date, 2026]" [S2], while IRB 2026-48 says 5 November 2026 [S4].
  - The Citation Checker should read the tables in the IRB text itself before the 2027 figures ship.
  - The 2027 plan, HSA and Medicare figures in part 2 (§11, §16) have no such problem [S35; S37; S61].
  - **Decided (lead, 2026-12-03):** 2027 becomes a built-in year once the US pack's Verifier (D6) has read the 2027 tables in the IRB 2026-48 text itself. Until then 2026 is the latest built-in year (§3.2).
- **Q5. Counting 59½ in months.** No source read defines how the half year is counted. Proposed: access opens in the first month starting on or after the date six calendar months after the 59th birthday (§1.2).
  - **Decided (lead, 2026-12-03):** As proposed (§1.2).
- **Q6. Qualifying surviving spouse.**
  - It needs a dependent child [S6 §2(a)(1)(B)], which the pack can't test at 1.0.
  - **Proposed.** Single from the year after death, listed (§2.3).
  - **Or** let the user mark "survivor will have a dependent child" as a scenario fact and apply QSS for two years?
  - **Decided (lead, 2026-12-03):** As proposed: single from the year after death, listed in §10. No scenario fact at 1.0 (§2.3).
- **Q7. Spouse more than 10 years younger.**
  - The Joint and Last Survivor Table then gives a smaller RMD [S23 (c)(2)].
  - The pack knows both dates of birth but not the beneficiary designation.
  - **Question.** Model it, assuming the spouse is sole beneficiary as §6 does, or list it?
  - **Decided (lead, 2026-12-03):** List it (§10). The Uniform Lifetime Table is used for everyone (§5.2).
- **Q8. In-service withdrawals from 401(k) and 457(b) plans.**
  - **The statute.** A 457(b) can't pay before severance or 59½ [S18 §457(d)(1)(A)]. A 401(k) can't pay deferrals before, among others, severance, hardship, or 59½ in profit-sharing plans [S14 §401(k)(2)(B)]. The rest is plan rules.
  - **Proposed.** 457(b) `Closed` while working and under 59½. 401(k) `Penalised` while working and under 59½, as if the plan pays, and listed.
  - **Or** `Closed` for both?
  - **Decided (lead, 2026-12-03):** As proposed: 457(b) `Closed`, 401(k) `Penalised`, listed in §10 (§4.3).
- **Q9. HSA withdrawals.** Assume they pay qualified medical expenses (tax-free), as eelozano does? Or tax them as non-medical, as income plus 20% before 65? (§4.2, §8 U2.)
  - **Decided (lead, 2026-12-03):** Assume qualified medical expenses (tax-free), as eelozano does. Listed in §10 (§4.2).
- **Q10. The April 1 deferral of the first RMD.** Proposed: not modelled; each RMD is taken in its own year (§5.3).
  - **Decided (lead, 2026-12-03):** As proposed: not modelled (§5.3).
- **Q11. Qualified dividends.** Treat every dividend from a taxable account as qualified? Or carry a "qualified share" on the account (default 100%) and tax the rest as ordinary (§8 U3)?
  - **Decided (lead, 2026-12-03):** Every dividend is qualified at 1.0. Listed in §10. No new account field (§3.1, §8 U3).
- **Q12. RMD in a stub first period.** Proposed: the full year's RMD less year-to-date distributions, not prorated (§5.3). eelozano prorated it.
  - **Decided (lead, 2026-12-03):** As proposed: the full year's RMD less distributions to date (§5.3).
- **Q13. Employer-plan RMDs while still working.**
  - The RBD is the later of the age year and the year the employee retires from that employer [S22 (b)(1)].
  - **Question.** Use the person's retirement month for every plan account (U5)? Or ignore the exception and start plan RMDs at the applicable age, as for IRAs?
  - **Decided (lead, 2026-12-03):** Use the person's retirement month for every plan account (§5.3, §8 U5).
- **Q14. Capital losses: resolved in part 2.** §13.1 applies §1211(b) and §1212(b) and carries losses forward, following the lead's decision for the UK pack (seam C9). Q24 lists what remains open.
  - **Decided (lead, 2026-12-03):** Resolved already (§13.1).
- **Q15. Statute text.**
  - uscode.house.gov was unavailable, so every section of the Code was read on LII (§0). Part 2 read Title 42 there too.
  - The Citation Checker should confirm that no law after Pub. L. 119-21 amended §§1, 63, 151, 401(a)(9), 1411 or 72(t). uscode.house.gov said it was current through Pub. L. 119-149 of 23 November 2026.
  - Part 2 adds §§36B, 86, 121, 219, 223(b), 402(g)/(h), 408A(c), 414(v), 415(c), 1211, 1212 and 42 U.S.C. §§402, 415, 416, 426 and 1395r.
  - **Decided (lead, 2026-12-03):** Accepted as read; see Q42.
- **Q16. Inherited accounts for a survivor under 59½.** Accept "treat as own" with a warning at 1.0 (§6.3)? Or add an inherited-IRA kind, with no 10% additional tax and beneficiary RMDs?
  - **Decided (lead, 2026-12-03):** Treat as own, with a warning, at 1.0. No inherited-IRA kind (§6.3).

**From part 2:**
- **Q17. The Social Security inputs.**
  - **The PIA.** The pack takes the benefit at full retirement age in today's money and doesn't compute the formula (§12.1). Accept?
  - **Why ssa.gov is uncited.** ssa.gov refused every automated request, so the full retirement age tables were derived from §416(l). The Verifier should derive them again (§12.2).
  - **Decided (lead, 2026-12-03):** Accept the entered PIA. The Verifier derives the full-retirement-age tables again (§12.1, §12.2).
- **Q18. Delayed credits from the claim month.** The model applies all credits from the claim month, not from the next January [S54 §402(w)(3)] (§12.4). Accept the small overstatement, or model the January step?
  - **Decided (lead, 2026-12-03):** Accept the small overstatement. Listed in §10 (§12.4).
- **Q19. Survivor claiming.** The survivor is assumed to take the larger benefit as early as possible, from the month after the death, or 60 if later (§12.6). Accept, or add a survivor claim-age decision?
  - **Decided (lead, 2026-12-03):** Accept (§12.6).
- **Q20. Plan limits the sources left open.**
  - **457(b) coordination.** No coordination between §457(c) and §402(g) was found, so the two limits are separate (§11.1).
  - **457(b) and 415(c).** Proposed: a governmental 457(b) is not counted toward 415(c) (§11.2).
  - **Higher-limit SIMPLE at 60–63.** No separate catch-up was published; proposed: $3,850 (§11.5).
  - **Rounding.** The rounding rule for each limit when the figures timeline projects a later year was not read.
  - **Request to the Citation Checker.** Confirm each of these from §457, §415 and §414(v).
  - **Decided (lead, 2026-12-03):** Accept each proposal. The Verifier confirms each from §457, §415 and §414(v), and the rounding rule when the figures timeline projects a later year (§11.1, §11.2, §11.5, §19).
- **Q21. IRA phase-outs before withdrawals.** Test the IRA phase-outs on the AGI at step 2 and warn at `end_period` if the settled AGI would have allowed less (§11.4, U9)? Or refuse IRA contributions in any year with planned withdrawals?
  - **Decided (lead, 2026-12-03):** Test on the step-2 AGI and warn at `end_period` (§11.4).
- **Q22. HSA details.**
  - **Medicare.** Proposed: Medicare entitlement starts with the month of the 65th birthday.
  - **Family coverage.** One family limit per household, plus each spouse's own $1,000 at 55+.
  - **Employer contributions** count toward the limit.
  - None of these was read in the statute (§11.6).
  - **Decided (lead, 2026-12-03):** Accept the three proposals. The Verifier confirms them from §223 (§11.6).
- **Q23. The first month of Social Security.** The regulation on whether a person must be 62 for the whole month was not read (§12.3). Proposed: from the month after the 62nd birthday month, except for people born on the 1st or 2nd, who start in the birthday month. That is a guess to be confirmed from 20 CFR part 404 subpart D.
  - **Decided (lead, 2026-12-03):** Accept the proposal. The Verifier confirms it from 20 CFR part 404 subpart D (§12.3).
- **Q24. Capital-loss details.**
  - **The senior deduction.** Does it count in "adjusted taxable income" [S50 §1212(b)(2)(B)]?
  - **At a death.** What happens to a joint carry-forward? Proposed: half survives, as a convention (§13.1).
  - **Decided (lead, 2026-12-03):** The seniors deduction is added back in adjusted taxable income, as a deduction under §151. The Verifier confirms the section it sits in. Joint carry-forward at a death: half survives, as a convention, listed in §10 (§13.1).
- **Q25. Property-sale details.**
  - **No basis.** If no basis is entered, a zero basis with a warning (§13.2).
  - **Inherited property.** The basis step-up for inherited property (§1014) and its interaction with C8.
  - **Personal-use losses.** A loss on a non-main home that is not investment property is floored at zero (§13.3). The rule was not read.
  - **Decided (lead, 2026-12-03):** Accept the proposals. The step-up applies to the deceased's share only (§1014(b)(9); see Q36c) (§13.2, §13.3).
- **Q26. ACA.**
  - **The law.** It is the 400% ceiling for 2026 [S52]. No extension was found enacted. H.R. 1834 passed the House on 8 January 2026 and is a proposal.
  - **The poverty guidelines.** They are published by HHS (aspe.hhs.gov or the Federal Register), which is not on the source list. May the Rule Researcher add them as a source for `us.aca_ceiling_near` (§15)?
  - **Decided (lead, 2026-12-03):** The 400% ceiling, as the law for 2026. Add the HHS poverty guidelines (aspe.hhs.gov or the Federal Register) to the source list for `us.aca_ceiling_near`. H.R. 1834 is a proposal, listed in §19 (§15.2, §15.3).
- **Q27. The no-tax states confirmed only by search excerpts.** These are AK, FL, NV, NH, SD, TX and WY.
  - **New Hampshire.** Repeal of the Interest and Dividends Tax from 2025 was seen only in excerpts. Every NH site refused the request.
  - **Wyoming.** No revenue page was found.
  - **Request.** The Citation Checker should open each page (§17.3).
  - **Decided (lead, 2026-12-03):** The state research issue (#73) opens each page (§17.3).
- **Q28. Washington.**
  - **Capital gains.** The 2027 capital gains deduction, the indexing rule (RCW 82.87.150), and whether the $1,000,000 for the 2.9% tier is per person or per household (§17.3.1).
  - **The 2028 income tax.** Whether it is subject to referendum or challenge. The definition of Washington base income (§19).
  - **Decided (lead, 2026-12-03):** Per person, as RCW 82.87.040(1)(b) reads (Q41b). The 2028 Washington income tax is a proposal until it is in force; listed in §19, not a `ScheduledChange` (§17.3.1).
- **Q29. California.**
  - **Phase-out thresholds.** The 2026 thresholds are not published. Carry 2025 forward by 3.4% as an estimate, or wait (§17.4)?
  - **HSA.** Its treatment in California was not read.
  - **Statutes.** The statute text was not reachable.
  - **Decided (lead, 2026-12-03):** No estimate. Later years follow the pack's indexing rule from the last published year, and the Figures screen says so. California HSA treatment: listed in §10 (§17.4).
- **Q30. New York.**
  - **Read in summary only.** §601 and §612 were read only through a summary. The supplemental tax isn't modelled until read verbatim.
  - **Still to confirm.** The 2026 standard deduction; the 2033 table; capital gains as ordinary income; whether conversions use the $20,000 exclusion (§17.5).
  - **Decided (lead, 2026-12-03):** The supplemental tax is a warning only until read verbatim. The state research issue (#73) re-reads New York verbatim (§17.5).
  - **Superseded in part (#98).** Q55 replaces the supplemental-tax decision above: it is now modelled. Q56 reverses "no" on whether a Roth conversion counts toward the $20,000 exclusion. The decided line above is kept as written; §17.5 follows Q55 and Q56.
- **Q31. Illinois.** The 35 ILCS 5/201, 203 and 204 text, and the exemption's indexing, were not reachable. Is a `DefinedBenefit` pension subtracted as qualified-plan income (§17.7)?
  - **Decided (lead, 2026-12-03):** Yes: a `DefinedBenefit` pension is subtracted as qualified-plan income. The state research issue (#73) reads 35 ILCS 5/203 to confirm (§17.7).
- **Q32. Ohio.**
  - **The gap.** No 2026 figures; HB 96 changes from 2026 were not read.
  - **Proposed.** Ohio uses the user rate with a warning until the 2026 booklet is published (§17.8). Accept?
  - **Decided (lead, 2026-12-03):** Accept: Ohio uses the user rate, with a warning, until the 2026 booklet is published (§17.8).
- **Q33. States outside the set.**
  - **The rate.** Base for the user-entered rate: AGI less Social Security (proposed), AGI, or federal taxable income (§17.9).
  - **GA, NC, MI, NJ and VA.** The second five need research before they join the set (§17.1).
  - **Decided (lead, 2026-12-03):** The user-entered rate applies to AGI less Social Security. GA, NC, MI, NJ and VA: researched in the state research issue (#73) before they join the set (§17.1, §17.9).
- **Q34. Extra milestones.** Are `us.age_55`, `us.age_60_survivor` and `us.ss_age_70` added, or exempted from the pack test (§18)?
  - **Decided (lead, 2026-12-03):** Add the three milestones (§18).

**From the citation check (#70).** Each item below is something the Citation Checker could not settle from the source; none is decided here.
- **Q35. Wording against the sources (filing status, MAGI).** (a) §2.3 (line 155) says the home is of a "dependent" child; S26 test 3 says a child the person "can claim as a dependent or could claim as a dependent except that" the child had gross income of $5,200 or more, filed a joint return, or the person could be claimed as a dependent; foster children are excluded. Is the plain word acceptable? The conclusion (the pack cannot test it) holds. (b) §3.6 (line 256) says MAGI is "AGI plus foreign exclusions"; S29 line 2e lists Puerto Rico excluded income, Form 2555 exclusions and Form 4563 (American Samoa).
  - **Decided (lead, 2026-12-03):** (a) Use the plain word, with a footnote giving S26's test (§2.3). (b) List the three exclusions S29 names (§3.6).
- **Q36. Access and death wording.** (a) §4.3 (line 327) cites S12 §72(t)(10) for the age-50 rule ("age 50 or 25 years of service, whichever is earlier"); §0 does not list (t)(10) in S12. Add it and reword? (b) Lines 331 and 1163: the §401(k)(2)(B)(i) events are the in-scope subset; the statute and paragraph (10) list more (plan termination and others). Say "among others"? (c) §6 (line 427) says the survivor's taxable-account basis is fair market value at death [S20 §1014(a)(1)]; for jointly held assets that is the deceased's share only (§1014(b)(9), not read). Reword to "the deceased's share"? (Compare line 732 and Q25.)
  - **Decided (lead, 2026-12-03):** Yes to all three: add (t)(10) to S12 (§0) and reword (§4.3); "among others" (§4.3, Q8); "the deceased's share" (§6.1, §6.2).
- **Q37. Contribution rules not covered.** (a) §414(v)(5)(B) (S40) adds a second test for catch-up eligibility: no other elective deferrals can be made because of a limit (line 468). Does the spec say a catch-up applies only once the ordinary limit is reached? (b) Line 489 says annual additions "with one employer"; the §415(c)(1) text in S41 does not say so, and any aggregation rule is in other §415 subsections. Keep, widen S41, or reword? (c) §223(b)(8) (not in S44): a person who is an eligible individual in the last month of the year is treated as eligible for all twelve months, with a testing period and a 10% additional tax (lines 558, 561). Cover it, or list it in §10? (d) SIMPLE IRA (line 504, now corrected to the statute): what should `us.simple_employer_above_statute` compare against, given the lower-match and larger-employer 4%/3% elections?
  - **Decided (lead, 2026-12-03):** (a) Yes: a catch-up applies only once the ordinary limit is reached (§11.1). (b) Reword to match S41 (§11.2). (c) List the last-month rule in §10 (§11.6). (d) Compare against the statutory 3% match; the lower-match and larger-employer elections are listed in §10 (§11.3).
- **Q38. Earliest Social Security claim.** Line 632 and §18 cite S56 §416(l)(2) for "the earliest claim is the month the person reaches 62"; (l)(2) defines the early retirement age as 62 (60 for widow(er)s) and says nothing of the month. Reword to "the earliest age is 62" and leave the month to Q23?
  - **Decided (lead, 2026-12-03):** Reword to "the earliest age is 62", leaving the month to Q23 (§12.3, §18).
- **Q39. Medicare and California citations.** (a) Lines 815 and 826 say "(on 2024 income) [S60]" and "(on 2025 income) [S61]"; the CMS sheets do not state the income year, which comes from S58. Cite "[S58; S60]" and "[S58; S61]"? (b) Line 916: the 2026 senior exemption credit "at the personal amount" is an inference; S66 prints only $158 (single) and $316 (joint, in a row for "personal and senior exemption credit amount for joint filers or surviving spouses"); the $153 senior figure is from the 2025 booklet (S67). Accept, or mark "inferred"?
  - **Decided (lead, 2026-12-03):** (a) Cite "[S58; S60]" and "[S58; S61]" (§16.2). (b) Mark it "inferred" (§17.4).
- **Q40. New York and Ohio.** (a) The $20,000 exclusion (lines 960, 963) is modelled on all `PensionTaxable` + `Annuity` + non-government `DefinedBenefit`; S69 §612(c)(3-a) and S70 line 29 allow periodic payments from employer plans and IRA or annuity distributions in any form, but not lump-sum 401(k), 403(b) or 457 distributions. Limit non-IRA employer-plan amounts to periodic withdrawals, or keep the simplification and list it in §10? (b) The Ohio 2025 schedule printed in S78 p. 18 and S79 is inconsistent: "$342 + 2.75% over $26,050" gives $2,375.63 at $100,000, but both print "$2,394.32 + 3.125% over $100,000" (the 2024 base). Use the printed $2,394.32, or the arithmetic $2,375.63 (a difference of $18.69 above $100,000)? (c) The S68 revision date "2025-07-11" could not be confirmed in the summary read; S68 and S69 were read through a summary only (nysenate.gov refused automated requests).
  - **Decided (lead, 2026-12-03):** (a) Keep the simplification and list it in §10 (§17.5). (b) Use the printed $2,394.32, as Ohio's own schedule; note the difference (§17.8). (c) The state research issue (#73) re-reads S68 and S69 verbatim (§17.5).
- **Q41. Washington and the no-tax states.** (a) Line 896 says no carry-forward of a Washington loss was read; RCW 82.87.040(3) (in S80) allows no carryover or carryback of a negative gain, except a federal carryforward attributable to sales allocated to Washington. Cite it? (b) The model applies the $1,000,000 threshold per household (lines 894, 897, Q28), but RCW 82.87.040(1)(b) reads "the portion of an individual's Washington capital gains exceeding $1,000,000", which is per individual; the spouse-sharing wording is only in .060 for the standard deduction. This may settle Q28. (c) Line 877 cites "Const. Art. 10 §1 bars one" to S85, but the Nevada page does not mention the constitution; find a source or drop the clause. (d) Line 895's base (federal net long-term gain) sits in RCW 82.87.020, which is not in S80. (e) S86 (Texas Constitution Art. 8 §24-a) could not be fetched, so the Texas row is unverified.
  - **Decided (lead, 2026-12-03):** (a) Cite it (§17.3.1). (b) Per person; this settles Q28's threshold question (§17.3.1). (c) Drop the clause unless a source is found (§17.3). (d) Widen S80 to include RCW 82.87.020 (§0). (e) The state research issue (#73) fetches the Texas constitution or cites the Comptroller's own page; until then the Texas row stays unverified (§17.3).
- **Q42. Official copy of the Code.** §0 Conventions and Q15: on 2026-12-03 uscode.house.gov returned 404 ("temporary format") and govinfo.gov returned 502, so no check of LII against an official copy was possible; the Code claims were checked against LII only.
  - **Decided (lead, 2026-12-03):** Accept LII. Repeat the check against an official copy when one can be fetched (the state research issue (#73) tries again) (§0 Conventions).

**From the state research (#73).** Raised by the Rule Researcher on 2026-12-03. The lead decided each on 2026-12-03 (#98).
- **Q43. Georgia's retirement income exclusion (§17.10).**
  - **(a) When the age counts.** Only "62 - 64" and "65 or older" were read; §48-7-27(a)(5)(D) was not reached. Does a person qualify for the whole year in which they reach the age, or only from the birthday? Proposed: reached by 31 December, NOT CONFIRMED.
  - **(b) Roth conversions.** Is a conversion a "taxable IRA distribution" for the exclusion? If yes, a person of 62 or over can convert up to the cap free of Georgia tax. Proposed: yes, because the worksheet follows the federal taxable IRA amount, NOT CONFIRMED.
  - **(c) A joint capital loss.** How the −$3,000 federal limit is split between spouses inside the exclusion is not stated. Proposed: by ownership, 50/50 for joint accounts.
  - **(d) Disability.** The under-62 route for the permanently and totally disabled is not modelled (§10).
  - **Decided (lead, 2026-12-03):** (a) The age counts if it is reached by 31 December (§17.10). (b) Yes: a conversion is a taxable IRA distribution for the exclusion, so a person of 62 or over can convert up to the cap free of Georgia tax (§17.10). (c) Split by ownership, 50/50 for joint accounts (§17.10). (d) Listed in §10.
- **Q44. Georgia 2027.** The rate (4.865%) and standard deduction ($30,750 / $15,375) steps depend on three tests determined by 1 December 2026, and no determination was found. Until one is: carry 2026's figures into 2027 with a warning, or assume the step? The 2027 $70,000 cap is unconditional.
  - **Decided (lead, 2026-12-03):** 2026's rate and standard deduction carry into 2027, with the warning `us.ga_2027_step_undetermined`, until the 1 December 2026 determination is read. The $70,000 cap from 2027 goes in (§17.10, §19).
- **Q45. North Carolina 2027 †.** Two readings, neither confirmed from the statute: (A) the Department's description of S.L. 2023-134, under which 2027 is 3.49% only if FY 2025-26 General Fund revenue exceeded $33.042 billion, with later cuts on later triggers to a 2.49% floor; (B) an unopened summary saying S.L. 2026-41 §44.1 replaced the triggers with 3.49% (2027–2029), 3.24% (2030–2032) and 2.99% (2033 on). ncleg.gov refused every request. Who certifies the revenue figure, and when, was not read either. Proposed: 2026 is built in; 2027 waits for G.S. 105-153.7 and S.L. 2026-41 to be read.
  - **Decided (lead, 2026-12-03):** Keep 2026's 3.99% for 2027 on, with the warning `us.nc_rate_after_2026_unsettled`, until S.L. 2023-134 or S.L. 2026-41 is read. Neither reading is modelled (§17.11, §19).
- **Q46. North Carolina details (§17.11).**
  - **(a) Bailey.** A per-person fact "Bailey-vested" (default no) covering that person's government `DefinedBenefit`? Other states' and some federal plans "may or may not be excluded"; the statute was not read.
  - **(b) Uniformed services retired pay.** Model it with a second fact, or leave it out (overstating tax for military retirees)?
  - **(c) Inferences.** The 2026 standard deduction (unchanged) and capital gains as ordinary income rest on Department publications and inference; no statute was read.
  - **Decided (lead, 2026-12-03):** (a) A per-person fact, "Bailey-vested" (default no), covering that person's government `DefinedBenefit` (§17.11). (b) Leave uniformed-services retired pay out; listed in §10. (c) Accepted, marked as inferred (§17.11).
  - **Superseded in part (Orchestrator, 2026-12-04, PR #154).** (a) is settled as a person fact, `nc_bailey_vested`, which needs the government pension person fact; §17.11 no longer calls it an entitlement fact. The decided line above is kept as written.
- **Q47. Michigan.** No Michigan source could be reached (§17.12). Keep Michigan under §17.9 until a Researcher can read it, or take the verified set without it? Either way, nothing about Michigan is stated in this spec.
  - **Decided (lead, 2026-12-03):** Michigan stays under §17.9 (the user-entered rate) until a Researcher can read it. It is not in the verified set (§17.1, §17.12).
- **Q48. New Jersey sources.** No N.J.S.A. section was read; every NJ rule rests on Division publications, and 2026 on a schedule page dated 28 September 2026. Accept the Division's publications for 2026, or wait for the statutes? Also: the joint 3.5% band prints a subtraction of $1,154.50, where the bands give $1,155.00. Use the printed figure (tax jumps $0.50 at $70,000) or the arithmetic?
  - **Decided (lead, 2026-12-03):** Accept the Division's publications for 2026. Use the printed $1,154.50 and note the arithmetic ($1,155.00) (§17.13).
- **Q49. New Jersey's other retirement income exclusion above $100,000.** The line 28a chart takes a percentage of pension income (line 20a); Worksheet D and the Division's $114,000 example take the percentage of total income (line 27). Reading line 27 gives a 62+ retiree with little earned income a large second exclusion; reading line 20a makes it zero in those tiers. N.J.S.A. 54A:6-15 was not read.
  - **Decided (lead, 2026-12-03):** Follow the Division's Worksheet D and its $114,000 example: a percentage of total income (line 27). Warn that the statute was not read (§17.13).
- **Q50. New Jersey and retirement accounts.**
  - **(a) Roth conversions.** The conversion goes on line 20a, and the pension exclusion covers line 20a, so on the forms' mechanics a conversion at 62+ can be excluded. No Division statement says so. Exclude, or tax in full?
  - **(b) NJ basis.** IRA contributions and 403(b), 457 and SEP deferrals were taxed by NJ, so the NJ taxable share of a withdrawal is smaller than the federal one. The pack doesn't track NJ basis. Use federal amounts with a warning (`us.nj_basis_not_tracked`), or add a user-entered NJ basis per account?
  - **Decided (lead, 2026-12-03):** (a) Exclude a conversion at 62 and over, as the forms' mechanics allow, with a warning (§17.13). (b) Use federal amounts with the warning `us.nj_basis_not_tracked`. No NJ basis field (§17.13).
- **Q51. New Jersey modelling choices.**
  - **(a) Owner of joint income.** When only one spouse is 62+, only that spouse's income is excluded. Split joint-account income 50/50?
  - **(b) Gains on a joint return.** Netted per return (one line) or per spouse? Proposed: per return.
  - **(c) Age 62.** The exclusions need a milestone at 62 (31 December rule), `us.nj_age_62`. Add it, or exempt it from the pack test?
  - **(d) HSAs.** NJ's treatment of HSAs was not read.
  - **Decided (lead, 2026-12-03):** (a) 50/50. (b) Per return. (c) Add `us.nj_age_62` (§18). (d) Listed in §10 (§17.13).
- **Q52. Virginia: the statute against the form.**
  - **(a) Filing threshold.** The statute measures it on VAGI plus the age deduction [S128]; the form uses VAGI after it [S136]. Under the form, more retirees owe nothing.
  - **(b) The age deduction for a couple.** Read per person, the statute would reduce each spouse's $12,000 by the full excess; the worksheet reduces the pooled $24,000 once. Proposed: the worksheet.
  - **(c) The Spouse Tax Adjustment's cap.** The schedule gives at most $257.50 (5.75% × $17,000 − $720); the worksheet prints $259. The $259 and the worksheet are not in the Code. Use the formula or the printed cap?
  - **Decided (lead, 2026-12-03):** The Code of Virginia was read, so follow it on all three: (a) the filing threshold on VAGI plus the age deduction; (b) the age deduction per person, as the statute reads; (c) the formula cap of $257.50. Note where the form differs (§17.14).
- **Q53. Virginia dates and splits.**
  - **(a) The age date for 2026.** The extra exemption and age deduction follow the 2025 form's "on or before 1 January of the next year" rule; the 2026 date is inferred, as the 2026 form is not out.
  - **(b) A federal qualifying surviving spouse.** How Virginia treats one was not found (the pack files the survivor single from the year after death, §2.3).
  - **(c) Each spouse's VAGI** for the STA follows account ownership and splits joint accounts 50/50, a model convention.
  - **Decided (lead, 2026-12-03):** (a) Accept the inferred date. The Verifier checks it against the 2026 form when it is published. (b) Listed in §10. (c) Accepted as a convention (§17.14).
- **Q54. New Hampshire and Wyoming (§17.3).** New Hampshire's repeal of the Interest and Dividends Tax is still confirmed by no fetched page: every NH host refused. Wyoming is confirmed by the State's site and the Legislative Service Office [S96; S97], not by a revenue department page. Accept those two Wyoming sources, and ship New Hampshire as zero tax on the strength of the repeal date alone?
  - **Decided (lead, 2026-12-03):** Accept the two Wyoming sources. New Hampshire stays out of the verified set until a page is read; users enter the rate (0) (§17.1, §17.3).
- **Q55. New York's supplemental tax (§17.5).** §9 Q30 made it a warning until it was read verbatim; it now has been, and §17.5 states the formula for 2026, 2027–2032 and 2033 on. Q30's decided line is kept as written, so the warning stands until the lead rules. Model it now? If so: (a) the statute's fixed first-band benefit ($333 joint, $567 single for 2026) or the Department's worksheet method ($332.60 and $567.35, with the fraction rounded to four decimals)? (b) a convention for *T* exactly at $27,900 joint or $80,650 single, which falls in neither the "less than" rule nor the "greater than" row.
  - **Decided (lead, 2026-12-03):** Model the supplemental tax now, with the statute's fixed first-band figures. This replaces Q30's warning-only decision; §17.5 is updated to match. The lead did not rule on (b), the convention for *T* exactly at $27,900 joint or $80,650 single; it stays open (§17.5).
- **Q56. New York and Roth conversions.** §612(c)(3-a) covers IRA distributions "whether or not the payments are periodic in nature". A conversion is a taxable IRA distribution, so the text can be read to include it; neither the statute nor the instructions address it. Q30 proposed no, and §17.5 keeps that until the lead rules. Q40(a)'s decision (apply the $20,000 to all employer-plan amounts, listed in §10) is also kept, though the verbatim text confirms the law admits employer-plan payments only when periodic. Include conversions after 59½ in the $20,000, or not?
  - **Decided (lead, 2026-12-03):** Yes: a conversion counts toward the $20,000, as §612(c)(3-a) reads. This reverses Q30's "no"; §17.5 is updated to match. Q40(a) stands as decided (§17.5).
- **Q57. The official Code copy (§0, Q42).** The uscode.house.gov release point for Title 26, current through Pub. L. 119-149, was read [S98]. It shows one amendment after Pub. L. 119-21 to a section the spec cites: Pub. L. 119-108 added §63(b)(8) (qualified net disaster losses), from 2025. Listed in §10 as not modelled; accept? Title 42 was not checked against an official copy; does the Citation Checker want that too?
  - **Decided (lead, 2026-12-03):** Accept, listed in §10. Title 42 is checked against an official copy by the US Verifier (#84) (§0 Conventions, §10).

**From the citation check of #73.** Each item below is something the Citation Checker could not settle from the source. The lead decided each on 2026-12-03 (#98).
- **Q58. New Jersey: tax at or below the filing threshold (§17.13).** The 2025 NJ-1040 instructions say a return is required only if line 29 is above $20,000 ($10,000 single) [S121 pp. 3, 20]. They do not say that the tax is zero, or that the tax lines are skipped, at or below it; "the cliff" is an inference from "not required to file". N.J.S.A. 54A:2-4 was not read. Model the tax as zero at or below the threshold?
  - **Decided (lead, 2026-12-03):** Tax is zero at or below the threshold, marked as inferred. The Verifier reads N.J.S.A. 54A:2-4 (§17.13).
- **Q59. New Jersey: deductions left out of §17.13.** The instructions allow a medical expenses deduction (line 31, Worksheet F: expenses over 2% of line 29) and other deductions on lines 31 to 37c, and a $1,500 exemption per other dependant [S121 p. 7, lines 31–38, Worksheet F]. §17.13 says "no standard deduction" and subtracts only the $1,000 exemptions, and §10 does not list these. Add them to §10, or model the medical deduction (it needs a medical-expense tag the model lacks, as for HSAs, §4.2)?
  - **Decided (lead, 2026-12-03):** List them in §10 (§17.13).
- **Q60. New York: rows the text omits (§17.5).** (a) The supplemental tax applies "for every filing status", but only the joint and single tables are written out; head of household has its own tables in §601(d-5)(2), (d-6)(2) and (d-7)(2) [S68], and it is not offered at 1.0 (§2.1). (b) The standard deduction table has a separate $3,100 for a single person claimed as a dependant (item C) and $11,200 for head of household [S70 p. 10]. Say so in §17.5, or leave it as the §2.1 cut-off?
  - **Decided (lead, 2026-12-03):** List them in §10 (head of household and dependant filers are not offered at 1.0) (§17.5).
- **Q61. Georgia: inferences stated as rules (§17.10).** (a) "Neither spouse can use the other's unused amount" is cited to S109, which (read only through a fetch summary) says "One spouse may not use any income attributable to the other spouse in the calculation of his or her retirement exclusion"; the unused-amount reading follows from "each must qualify on a separate basis" [S99 p. 21] and the per-person worksheet [S100]. (b) S100 line 4 ("Maximum Earned Income") prints no figure; the $5,000 comes from S99 p. 21, S105 and S107. (c) The enrolled text of HB 463 [S101] loses its strike-through, so whether the old §48-7-20(a.1)(2) and (3) tests survive beside the new §48-7-27(a)(1.1) tests cannot be told from the extract; the effect is the same (each step is delayed on the same three tests). Accept these, or read the Code?
  - **Decided (lead, 2026-12-03):** Accepted, with each point marked as inferred (§17.10).
- **Q62. Georgia: when the $1,300 age addition ended (§17.10).** S111 lists the addition for 2021 and 2022 and none for 2024, and says only "no changes" for 2023. HB 1437 [S105] shows the old text of §48-7-27(a)(1)(D) inside a strike-through the extract lost. It matters only for history; 2025 and 2026 have no addition [S99 p. 16].
  - **Decided (lead, 2026-12-03):** History only. No decision is needed.


**From the default assumptions (#593, 2026-12-21).** These are not legal questions. They are choices of cited defaults, recorded here as uk.md §21.6 and §22.7 record the UK's.
- **Q63. Inflation default (§20.2).** The options are 2.4%, the Trustees' intermediate ultimate CPI-W assumption [S145], or 2.0%, the Fed's longer-run goal on PCE [S146].
  - The Researcher proposes 2.4%. It is the official assumption for the index that the COLA and this field share.
  - 2.0% mirrors the UK's choice of a central bank target more closely.
  - **Decided (lead, 2026-12-21):** 2.4%, the Trustees' intermediate CPI-W assumption [S145].
- **Q64. Returns (§20.3).** No primary source gives a return for a mixed portfolio, or any volatility or correlation.
  - Does `very_conservative` take the Trustees' 4.7% nominal ultimate rate on trust fund Treasuries [S145 p. 123], labelled as a Treasury rate, or no default?
  - Every other tier, all volatility and the correlation have no default (proposed).
  - Does a cited plan's deterministic line use `Arithmetic`, as in the UK (uk.md §21.6 decision 4)?
  - **Decided (lead, 2026-12-21):** 4.7% on `very_conservative` only, labelled as a Treasury rate. The other tiers' returns move to #614, because the lead later ruled that every tier in every pack gets a default. Volatility and correlation get none here. A cited plan's deterministic line uses `Arithmetic`: yes, as in the UK.
- **Q65. Survivor share (§20.4).** The options are 0.71, from the SPM's two-adult scale of 1.41 [S149], or 0.79, the 2025 official thresholds' ratio for a householder 65 or over [S150]. Both are our division of published figures.
  - The Researcher proposes 0.71.
  - **Decided (lead, 2026-12-21):** 0.71, from the SPM scale [S149]. The division is ours.
- **Q66. Life expectancy (§21).** The available table is the NCHS 2024 **period** table [S147]. A period figure is likely about 0.7 to 0.9 year shorter at 65 than a cohort one, which flatters the plan.
  - The Researcher proposes Table 1 (total population), as published, rather than a blend of Tables 2 and 3.
  - Should someone fetch SSA's cohort tables from ssa.gov by hand, which automated requests cannot reach, to replace it with a cohort basis like the UK's?
  - **Decided (lead, 2026-12-21):** the NCHS 2024 Table 1 period figures now, labelled as period figures. SSA cohort tables later (#611).
---

## 10. What it doesn't model

The pack lists these on the Figures screen and in reports (docs/07 §15.3). Each names where the rule is.
- **Not repeated here.** The items in docs/07 §15.3's "both packs" list and its US list apply too: FICA, ACA subsidies, spousal benefits while both are alive, IRMAA beyond a warning, Medicare premiums beyond an expense, states outside the verified set, and filing statuses other than single and joint.

**Filing and deductions**
- Head of household, married filing separately, and qualifying surviving spouse (the survivor files single from the year after death) (§2.3, §9 Q6).
- Itemised deductions, and the addition to the standard deduction for blindness (§3.4).
- The Tax Table's $50 bands: tax is computed by the rate schedule at every income (§3.3).
- Credits of every kind, and the alternative minimum tax.
- The seniors deduction from 2029 (it ends by law), and its SSN condition (assumed met) (§3.6).
- The three exclusions that modified AGI adds back: Puerto Rico income, the exclusions claimed on Form 2555, and American Samoa income (Form 4563) (§3.6, §9 Q35).

**Income**
- Social Security and Medicare tax on pay (FICA): not taken off, so take-home pay is overstated in working years. A run with pay in it says so in one warning, `us.pay_tax_not_modelled` (#608); modelling it is #609.
- Short-term capital gains: every realised gain is long-term (§3.1, §8 U4).
- Non-qualified dividends: every dividend is treated as qualified (§3.5, §9 Q11).
- Collectibles and unrecaptured §1250 gain (the 25% and 28% rates of §1(h)) (§3.5).
- Rental income as anything but passive for the NIIT (§3.7).

**Retirement accounts**
- After-tax (nondeductible) basis in a traditional IRA or plan, and the pro-rata rule (§4.1, §5.4).
- The Roth five-year periods: qualified-distribution periods are assumed met, and the five-year clock on conversions is not modelled (§4.1, §5.4).
- The Roth 401(k)'s pro-rata recovery of basis (§72(e)(8)) on a non-qualified distribution: it was not read, so every Roth kind uses the Roth IRA's ordering rule, basis first, and an early Roth 401(k) withdrawal says so (§4.4).
- The Roth catch-up test after a stub first year: without year-to-date facts the wages recorded for that year are only the months the plan covers, so they can understate the next year's test (§11.1).
- The SIMPLE IRA's 25% rate in the first two years, and its two-year bar on conversion (§4.3, §5.4).
- Exceptions to the 10% additional tax other than 59½, death and the Rule of 55: disability, substantially equal periodic payments, medical expenses, first home, education, the public-safety age 50, and the rest (§4.3).
- Separation from a particular employer: the Rule of 55 and the plan RBD use the person's one retirement date (§4.3, §8 U5).
- Access that opens part way through a period: 59½ and the Rule of 55 count from the first period that starts on or after their date, so with yearly periods a withdrawal later in the year they are reached is treated as early (§1.3, §4.3).
- Plan rules on in-service withdrawals beyond the statutory minimum: a 401(k) is treated as paying in service (`Penalised`) while the owner works and is under 59½ (§4.3, §9 Q8).
- Amounts rolled into a 457(b) from other plans, and non-governmental 457(b) plans (§4.3).
- HSA withdrawals for anything other than qualified medical expenses: every withdrawal is assumed to pay them (§4.2, §9 Q9).

**Required minimum distributions**
- The deferral of the first RMD to 1 April of the next year (§5.3, §9 Q10).
- The Joint and Last Survivor Table for a much younger spouse: the Uniform Lifetime Table is used for everyone (§5.2, §9 Q7).
- How the IRS lets several IRAs' RMDs be taken from any one: the model takes them pro rata (§5.2); 403(b) aggregation (§5.2).
- Qualified charitable distributions and qualifying longevity annuity contracts.
- The excise tax on a missed RMD: the model never misses one (§5.2).

**Death**
- Beneficiary designations: the surviving spouse is assumed to be the sole beneficiary of everything (§6).
- Inherited accounts kept as a beneficiary: the survivor treats each as their own, with a warning under 59½ (§6.3, §9 Q16).
- Estate and gift tax, and community property.

**Contributions (part 2)**
- The 457(b) special catch-up in the last three years before normal retirement age (§11.1).
- The later Roth catch-up dates for some governmental and collectively bargained plans (§11.1).
- Roth employer contributions; vesting; true-up matches; the extra SIMPLE non-elective contribution (§11.3).
- A self-employed person's compensation for a SEP: the model uses `Earnings` (§11.3).
- Nondeductible IRA contributions. They are refused, not recorded as basis (§11.4).
- HDHP deductible and out-of-pocket tests (§11.6).
- The HSA last-month rule: a person who is an eligible individual in the last month of the year is treated as eligible for all twelve months (§11.6, §9 Q37).
- The SIMPLE IRA's lower-match election and the larger employer's 4% match and 3% non-elective election: the pack compares against the statutory 3% match and 2% non-elective contribution (§11.3, §9 Q37).
- Limits on contributions to more than one employer's plan beyond §402(g): one employer is assumed (§8 U5).

**Social Security (part 2)**
- The PIA formula, earnings records, and wage indexing before 62. The PIA is entered (§12.1).
- Spousal benefits while both are alive (docs/07 §15.3). Divorced-spouse, child and parent benefits. The length-of-marriage condition for a widow(er) (§12.6).
- How work while receiving benefits affects them (not read).
- Delayed credits applied from the next January (§12.4). The recomputation at full retirement age (§12.3).
- Claiming a survivor benefit and an own benefit at different times. Remarriage. Disabled-widow(er) benefits (§12.6).
- The rounding of benefits and reductions (§12.3).
- The CPI-or-wages rule for a low trust fund (§12.5).
- The make-up rule after a fall in prices: a fall must be recovered before a COLA is paid [S55 §415(i)(1)(B)]. The model only floors each year's rise at zero (§12.5).
- COLA timing: a COLA is effective with December benefits and paid in January [S55 §415(i)(2)(A)(ii)]. The model grows benefits with its index from the plan start (§12.5).
- Fully insured status: assumed (§12.4).
- Tax-exempt interest in provisional income. Married filing separately (§12.7).

**Property and gains (part 2)**
- Gain on nonqualified use, partial exclusions, the nursing-home rule and military suspensions (§13.2).
- Depreciation recapture: the whole gain is taxed at long-term rates (§13.3).
- Losses on personal-use property: floored at zero unless the property is investment or rental (§13.3).
- A joint capital-loss carry-forward at a death: half survives, as a convention (§13.1, §9 Q24).
- The basis step-up of a deceased owner's share of a property (§13.2, §9 Q25, Q36): the seam can't reset it, so a death raises `us.property_basis_not_stepped_up` and a later sale may overstate the gain.
- Year-to-date facts (§3.8): a refund when the tax paid to date is above the year's tax; employer contributions to date; SIMPLE IRA and 457(b) contributions to date, so those limits start the year unused (warned).
- In a stub with year-to-date facts, the §401(a)(17) cut on employer money is proportional (1 − the limit ÷ the year's pay), not counted against the wages to date first, so it can keep more employer money than the law allows (§11.3).
- Year-to-date plan distributions are pooled across 401(k), 403(b) and 457(b) plans; each plan's own requirement is not checked against its own distributions.
- The §121 ownership and use tests for each owner separately: one answer for all owners (§13.2).
- The §121 two-year rules counted in months: whole tax years are used, against the taxpayer, so an exclusion in 2026 bars a sale through 2028 and a survivor's 2 years end with the tax year after the death (§13.2).

**Health (part 2)**
- ACA subsidies: a warning only (§15).
- IRMAA as a cost, its Part D surcharge, and appeals for a life-changing event (§16.2).
- Part B premium: the user enters it as an expense (§16.1).

**State tax (part 2)**
- States outside the verified set (a user rate). Ohio until its 2026 figures are published. Michigan, which could not be researched. New Hampshire, until a page is read: the user enters the rate (0) (§17.1, §17.3, §17.8, §17.9, §17.12, §9 Q47, Q54).
- Georgia: the disability route to the retirement income exclusion, the military retirement exclusion, the overtime and tips subtractions, the dependant deduction and the low income credit (§17.10).
- North Carolina: uniformed services retired pay, and the Bailey route for a State 401(k) or 457 (§17.11, §9 Q46).
- North Carolina: a person with both a Bailey-vested and a non-vested government pension has all of it treated as vested, since Bailey is a person fact (§17.11).
- New Jersey: NJ basis in IRAs and in 403(b), 457 and SEP plans; the disability route and the special exclusion; the blind, disabled and veteran exemptions; the property tax deduction or credit and other credits; the exemption for small business stock gains; the medical expenses deduction, the other deductions on lines 31 to 37c and the $1,500 exemption per other dependant; NJ's treatment of HSAs (§17.13, §9 Q51, Q59).
- Virginia: the low-income and earned income credits, the subtraction for US obligation interest, other narrow subtractions, and how Virginia treats a federal qualifying surviving spouse (the pack files the survivor single) (§17.14, §9 Q53).
- New York: the disability exclusion, the tips subtraction from 2026, and the periodic-payment test for employer-plan payments in the $20,000 exclusion (§17.5). The head of household supplemental tax tables (§601(d-5)(2), (d-6)(2), (d-7)(2)), the $3,100 standard deduction for a single person claimed as a dependant and the $11,200 for head of household: head of household and dependant filers are not offered at 1.0 (§17.5, §9 Q60).
- The federal deduction for qualified net disaster losses (§63(b)(8), added by Pub. L. 119-108), accepted (§0, §9 Q57).
- Part-year residence, and taxes on a former state's source income (§17.2).
- A person with both a government and a private defined benefit pension: the person fact "Receives a government pension" treats all of that person's `DefinedBenefit` income as government, for New York's subtraction (§17.5) and North Carolina's Bailey deduction (§17.11). The fact is per person, not per stream (docs/07 §5.6; Orchestrator's ruling on #83).
- California: the exemption credit reduction is worked on each dollar of AGI over the start ($6 per $2,500 of it), not by whole $2,500 steps; the senior credit uses the federal rule for who is 65 (§17.4).
- New York: the bases of the table tax for 2026 are built as the statute prints them for 2027 and 2033, each from the one before, rounded to the dollar (they reproduce the $1,174 joint and $4,191 single bases of §17.5); the Verifier reads the 2026 text of §601 to confirm them. Taxable income exactly at the first supplemental row's lower bound ($27,900 joint, $80,650 single) takes the "less than" rule (§9 Q55(b) is not decided).
- Local income taxes (§17.2).
- Pennsylvania tax forgiveness, and PA basis in plan contributions (§17.6).
- New Jersey: which plan a stub year's year-to-date deferrals went to is not entered, so when the person has any account marked "This is a 403(b) plan" they all stay in NJ wages (§17.13; decided, Orchestrator, 2026-12-04, PR #154).
- Pennsylvania: periods are yearly, so the year a person retires counts as a year at work. A payment from an employer plan, or an annuity's payment, in that year is taxed as if made before separation (§17.6).
- California's treatment of HSAs (§17.4, §9 Q29).
- New York's $20,000 pension and annuity exclusion is applied to all `PensionTaxable`, `Annuity` and non-government `DefinedBenefit` income, including lump-sum employer-plan distributions the law excludes (§17.5, §9 Q40).
- State estate and inheritance taxes (§14).

---

## 22. Default returns for every allocation tier (#614)

Issue #614. The lead ruled on 2026-12-21, in the review of #613, that every tier in every pack gets a default return with a stated basis, and that the user can change it. A new household should then project, and run Monte Carlo, as soon as it has an account, with no assumption to type in first. This overtakes the "no default" options in #613's §20.3 proposal and §9 Q64 for the tiers and fields covered here. The UK counterpart is uk.md §24.

Researched 2026-12-21 by the Rule Researcher. **Decided by the lead, 2026-12-21** (§22.8).

**What this section is, and is not.**
- Every figure below is an **assumption, not advice and not a forecast** (R17). The form shows it as an assumption, with its basis, and the user can change it. RetireCraft doesn't say that any tier, mix or figure is right for a household.
- Where a figure is **the app's own working** from published figures, this section says so and shows the working, so that the Verifier and the Citation Checker can repeat it (R21).
- **It builds on #613.** [S145] (the 2026 Trustees Report) and §20 are added by #613. This section is placed at the end of the file, and its source ids start at S151 and its questions at Q67, so that it doesn't clash with #613's S145–S150 and Q63–Q66.

### 22.1 What a tier is, and the mix this section assumes
As in uk.md §24.1: the code defines no mix for a tier; the only mix in the code is the back-test's `stock_share`, each tier's share in stocks with the rest in bonds, rebalanced every year (`historical::blend`). The same mix is proposed for both packs (Q67):

| Tier | Share in equities |
|---|---|
| `very_conservative` | 0% |
| `conservative` | 30% |
| `moderate` | 60% |
| `aggressive` | 80% |
| `very_aggressive` | 100% |

`very_conservative` at 0% is the tier #613 proposes to give the Trustees' Treasury rate (§20.3), so the two proposals agree. The mix is used only to work out the defaults below. It is not stored, and the app doesn't tell the user what to hold.

### 22.2 Sources

| Id | Document | URL | Updated |
|---|---|---|---|
| S145 | (added by #613) The 2026 Annual Report of the Board of Trustees of the OASI and DI Trust Funds: §V.B.7, interest rates (p. 123) | https://www.govinfo.gov/content/pkg/CDOC-119hdoc163/pdf/CDOC-119hdoc163.pdf | transmitted 18 June 2026; p. 123 re-read 2026-12-21 for #614, through `pdftotext` |
| S151 | Jordà-Schularick-Taylor Macrohistory Database, release 6: file `JSTdatasetR6.xlsx`, rows `iso` = USA, columns `year`, `eq_tr` (equity total return) and `bond_tr` (government bond total return); and the database page, with its terms of use, licence and the citations it requires. The same file as uk.md [S171] | https://www.macrohistory.net/database/ (file: https://www.macrohistory.net/app/download/9834512569/JSTdatasetR6.xlsx) | release 6 (2022); data to 2020; read 2026-12-21 for #614 |
| S152 | Chen, Elsherbiny, Duque Gabriel, Jordà, Kim, Schularick and Taylor, "Documentation on the JST Database Update 2016-2020": §2.2 (bond returns) and §2.3 (equity returns). The same document as uk.md [S172] | https://www.macrohistory.net/app/download/9918957869/JST_RORE_Documentation_R6.pdf | July 2022; read 2026-12-21 for #614 |
| S153 | Aswath Damodaran (NYU Stern School of Business), "Historical Returns on Stocks, Bonds and Bills: 1928-2024" (the page's title; its table runs to 2025): columns "S&P 500 (includes dividends)" and "US T. Bond (10-year)". Used only as a cross-check; no default rests on it | https://pages.stern.nyu.edu/~adamodar/New_Home_Page/datafile/histretSP.html | "Updated: January 5, 2026"; read 2026-12-21 for #614 |

- **What S151 is.** An academic dataset, free to download, built by university and central bank economists [S151]. Its returns are yearly, nominal and in US dollars. The bond series targets a 10-year maturity [S152 §2.2]. From 2016 its US equity returns come from Robert Shiller's data: the growth of the S&P Composite price index plus the growth of nominal dividends [S152 §2.3 and footnote 3]. The Kenneth R. French data library is used for the other countries, not for the US.
- **Attribution that S151's terms ask for.** Data on rates of return is to be cited as: Òscar Jordà, Katharina Knoll, Dmitry Kuvshinov, Moritz Schularick and Alan M. Taylor, 2019, "The Rate of Return on Everything, 1870–2015", *Quarterly Journal of Economics* 134(3), 1225–1298. The database as a whole is to be cited as: Òscar Jordà, Moritz Schularick and Alan M. Taylor, 2017, "Macrofinancial History and the New Business Cycle Facts", *NBER Macroeconomics Annual 2016*, volume 31. The paper itself was not read.
- **Licences.** S151 is under CC BY-NC-SA 4.0, which is not on standards/licences.md (Q72). S153 states no licence. It is a university page, not a commercial product, and it is used only as a cross-check.
- **Not used, and why.**
  - The SSA Office of the Chief Actuary's pages, including its memoranda on proposals that invest in equities, returned HTTP 403 on 2026-12-21, as before (§0). So no SSA assumption for equity returns is cited.
  - CBO returned 403 on 2026-12-21 (§20.2).
  - No federal publication read gives an expected return on equities, a volatility or a correlation (§20.3).
  - Fund and plan providers, including the Thrift Savings Plan's funds, are not used: they are fund providers (docs/07 §16.2).

### 22.3 Mean return: the working (the app's own working, from S145 and S151)
- **The bond rate.** **4.7%**, the Trustees' intermediate ultimate nominal rate on new trust fund securities, reached in 2042 [S145 p. 123]. It is the rate #613 proposes for `very_conservative` (§20.3). It is a yield: a compound rate, with no fee.
- **The equity premium.** From S151, US 1872–2020 (149 years): the geometric mean of equity total returns is 8.971% and that of government bond total returns is 4.488%. The difference is **4.483 points**.
- **A tier's return** = 4.7% + *e* × 4.483%, where *e* is its share in equities. It is rounded to one decimal place.

  | Tier | *e* | Working | Unrounded | Default |
  |---|---|---|---|---|
  | `very_conservative` | 0.0 | 4.700 | 4.700% | **4.7%** |
  | `conservative` | 0.3 | 4.700 + 1.345 | 6.045% | **6.0%** |
  | `moderate` | 0.6 | 4.700 + 2.690 | 7.390% | **7.4%** |
  | `aggressive` | 0.8 | 4.700 + 3.586 | 8.286% | **8.3%** |
  | `very_aggressive` | 1.0 | 4.700 + 4.483 | 9.183% | **9.2%** |

- **Why the geometric premium.** The Trustees' rate is a compound rate, and the UK pack's cited rates are medians or compound rates, entered as the mean with the `Arithmetic` deterministic line (uk.md §21.4, §21.6 decision 4). A compound premium added to a compound rate keeps the US figures of the same kind as the UK's. It is also the lower of the two premiums.
- **Cross-checks.**
  - The FCA review's midpoint equity premium over government bonds is 4.5% [uk.md S146 Table 1], almost the same as 4.483.
  - The arithmetic premium in S151 is 5.724 points (10.488% − 4.764%). With it the tiers would be 4.7%, 6.4%, 8.1%, 9.3% and 10.4% (Q68).
  - In S153, 1928–2025, the geometric means are 10.018% (S&P 500 with dividends) and 4.534% (10-year Treasury bond), a difference of 5.48 points. With it the tiers would be 4.7%, 6.3%, 8.0%, 9.1% and 10.2%.
- **What the figures are.** Nominal and before charges. The bond part is an official long-range assumption. The equity part adds a premium from US history (the app's own working), not a forecast.

### 22.4 Volatility: the working (the app's own working, from S151)
- **The data.** US `eq_tr` and `bond_tr` for 1872 to 2020, 149 years [S151].
- **A tier's yearly return** in year *y* is *e* × equities(*y*) + (1 − *e*) × bonds(*y*), the back-test's blend. **Its volatility** is the sample standard deviation (dividing by *n* − 1) of those 149 returns, rounded to one decimal place.
- **The asset classes, 1872–2020** [S151], shown for the working only:

  | Series | Arithmetic mean | Standard deviation | Geometric mean |
  |---|---|---|---|
  | US equities, total return | 10.49% | 17.76% | 8.97% |
  | US government bonds, total return | 4.76% | 7.82% | 4.49% |

  The correlation of the two yearly series is **0.063**.

- **The tiers**, with S153 (1928–2025) as a cross-check:

  | Tier | *e* | S151, unrounded | Default | S153, 1928–2025 |
  |---|---|---|---|---|
  | `very_conservative` | 0.0 | 7.821% | **7.8%** | 7.9% |
  | `conservative` | 0.3 | 7.877% | **7.9%** | 8.1% |
  | `moderate` | 0.6 | 11.296% | **11.3%** | 12.1% |
  | `aggressive` | 0.8 | 14.395% | **14.4%** | 15.6% |
  | `very_aggressive` | 1.0 | 17.764% | **17.8%** | 19.4% |

- **What the figures are.** The spread of nominal yearly returns in US history, not a forecast.
  - `conservative` is barely above `very_conservative`, because US equities and bonds have moved almost independently (0.063), so a little equity adds little spread.
  - `very_conservative`'s spread is that of a 10-year government bond's total return. A trust fund security held to maturity has none, but an account holding bonds moves with their prices.
  - With the window 1950–2020, the figures are 10.5% for `very_conservative`, 10.4% for `moderate` and 16.2% for `very_aggressive` [S151]. The whole record is proposed (Q69).

### 22.5 Correlation: the working (the app's own working, from S151)
The pack's default holds one value for every pair of tiers (uk.md §24.5). The correlations between the tiers' yearly returns, 1872–2020, for the proposed mix [S151]:

| | VC (0%) | C (30%) | M (60%) | A (80%) | VA (100%) |
|---|---|---|---|---|---|
| VC (0%) | 1 | 0.738 | 0.336 | 0.171 | 0.063 |
| C (30%) | 0.738 | 1 | 0.884 | 0.791 | 0.720 |
| M (60%) | 0.336 | 0.884 | 1 | 0.985 | 0.961 |
| A (80%) | 0.171 | 0.791 | 0.985 | 1 | 0.994 |
| VA (100%) | 0.063 | 0.720 | 0.961 | 0.994 | 1 |

- **Default: 0.66**, the mean of the ten correlations above the diagonal (0.6644), rounded to two places. S153, 1928–2025, gives 0.647.
- One value can't hold this pattern, which runs from 0.06 for the two end tiers to 0.99 for neighbouring ones (uk.md §24.5 and Q42 explain the effect). It matters only when a household has accounts in more than one tier.

### 22.6 Defaults
Every row is an assumption, not advice (R17). The form shows each figure as an assumption, with its basis, and the user can change it.

| Field | Default | Basis | What it represents | Status |
|---|---|---|---|---|
| `returns.very_conservative` | **4.7%** | the Trustees' intermediate ultimate nominal rate on new trust fund securities [S145 p. 123] | a Treasury yield, long-range (reached in 2042); no equities; no fee | decided 2026-12-21 (#614) |
| `returns.conservative` | **6.0%** | the app's own working (§22.3): S145's rate plus 30% of the historical equity premium [S151] | nominal, before charges; 30% in equities | decided 2026-12-21 (#614) |
| `returns.moderate` | **7.4%** | the same, with 60% (§22.3) | the same; 60% in equities | decided 2026-12-21 (#614) |
| `returns.aggressive` | **8.3%** | the same, with 80% (§22.3) | the same; 80% in equities | decided 2026-12-21 (#614) |
| `returns.very_aggressive` | **9.2%** | the same, with 100% (§22.3) | the same; all equities | decided 2026-12-21 (#614) |
| `volatility.very_conservative` | **7.8%** | the app's own working (§22.4) from US history, 1872–2020 [S151] | standard deviation of nominal yearly returns: US government bonds | decided 2026-12-21 (#614) |
| `volatility.conservative` | **7.9%** | the same (§22.4) | the same, for 30% US equities and 70% bonds, rebalanced yearly | decided 2026-12-21 (#614) |
| `volatility.moderate` | **11.3%** | the same (§22.4) | the same, for 60% / 40% | decided 2026-12-21 (#614) |
| `volatility.aggressive` | **14.4%** | the same (§22.4) | the same, for 80% / 20% | decided 2026-12-21 (#614) |
| `volatility.very_aggressive` | **17.8%** | the same (§22.4) | the same: US equities | decided 2026-12-21 (#614) |
| `correlation` | **0.66** | the app's own working (§22.5) from US history, 1872–2020 [S151] | the mean correlation between the five tiers' yearly returns | decided 2026-12-21 (#614) |

**The alternative mix (20/40/60/80/100), for Q67.** `very_conservative` (20% in equities) becomes 4.7 + 0.897 = **5.6%**, with a volatility of **7.4%**. `conservative` (40%) becomes 4.7 + 1.793 = **6.5%**, with **8.8%**. The correlation becomes **0.85** (0.8451). Under that mix, the Trustees' rate is no longer any tier's return as it stands.

**What Monte Carlo then shows.** As in uk.md §24.6, the model reads each figure as the arithmetic mean, so the median path grows more slowly: at 4.4%, 5.7%, 6.8%, 7.4% and 7.8% (from `very_conservative` to `very_aggressive`). Converting each figure, as a median, to the mean that has it as its median would give 5.0%, 6.3%, 8.0%, 9.2% and 10.6% (uk.md Q43 puts the same choice for the UK).

### 22.7 Comparing the two packs
- **The US tiers are higher than the UK's.** `moderate` is 7.4% in the US and 5.0% in the UK. Against each pack's inflation default (2.0% in the UK, uk.md §21.3; 2.4% in the US, §20.2 and §9 Q63, #613), that is about 5.0% and 3.0% a year after inflation.
- **The cause is the bond rate beneath them.** The equity premiums are almost the same: 4.48 points here, and 4.5 points in the FCA review [uk.md S146 Table 1]. But the UK figures rest on government bonds at 2.0%, from a review of 2017, written when 10-year gilts yielded 1.30% [uk.md S146 p. 38]. The US figures rest on the Trustees' 4.7% of 2026 [S145 p. 123].
- **This is not an error**, but the lead should see it before the defaults are shown side by side (Q71). Each pack follows its own official sources.

### 22.8 Questions for the lead, and the rulings (§9 style; they continue §9's numbering after #613's Q63–Q66)
- **Q67. The mix behind each tier (§22.1).** The same question as uk.md Q39. **Recommendation:** equities at 0%, 30%, 60%, 80% and 100% in both packs, so that `very_conservative` keeps the Trustees' rate as #613 proposes. **Alternative:** 20/40/60/80/100 (§22.6).
  - **Decided (lead, 2026-12-21):** equities at 0%, 30%, 60%, 80% and 100% in both packs.
- **Q68. The source of the returns (§22.3).** No federal source read gives an expected return on equities or on a mixed portfolio (§20.3).
  - **Recommendation:** the Trustees' 4.7% for bonds [S145 p. 123], plus each tier's share of the geometric equity premium in US history, 4.483 points [S151]. The bond rate is official; the premium is the app's own working from an academic dataset, and it is close to the FCA review's 4.5% [uk.md S146].
  - **Alternatives:** the arithmetic premium of 5.724 points (tiers 4.7% to 10.4%), or S153's premium for 1928–2025 of 5.48 points (4.7% to 10.2%). Both are higher.
  - **Depends on §9 Q64 (#613):** this proposal takes 4.7% for `very_conservative`. The ruling on #614 means Q64's "no default" option no longer applies.
  - **Decided (lead, 2026-12-21):** the Trustees' 4.7% plus each tier's share of the compound (geometric) historical equity premium [S151]: 4.7, 6.0, 7.4, 8.3 and 9.2%.
- **Q69. The source of the volatilities (§22.4).**
  - **Recommendation:** US history, 1872–2020, from the JST dataset [S151], in each tier's mix. It is the same dataset and method as the UK pack's (uk.md Q41).
  - **Alternatives:** S153, 1928–2025, which is more recent and a little higher (7.9% to 19.4%), or the window 1950–2020.
  - **Decided (lead, 2026-12-21):** the JST dataset over the whole record (1872–2020) [S151], with JST's attribution: 7.8, 7.9, 11.3, 14.4 and 17.8%.
- **Q70. The correlation (§22.5).**
  - **Recommendation:** 0.66, as one value for every pair, which is what the pack's default can hold today.
  - **Alternative:** the history matrix in §22.5 as the default, which needs a contract-change issue for `DefaultAssumptions::correlation` (R22; uk.md Q42).
  - **Decided (lead, 2026-12-21):** a single correlation of 0.66, because a matrix would need a contract change (R22).
- **Q71. The two packs side by side (§22.7).** The US tiers are about 2 points higher than the UK's after inflation, because of the bond rate each pack's official source gives.
  - **Recommendation:** accept it. Show each figure with its basis. Look for a newer UK official source at the yearly figures procedure (R4; uk.md Q40). The OBR's long-term assumptions page, which might give a current UK bond rate, refused automated requests on 2026-12-21.
  - **Decided (lead, 2026-12-21):** the gap between the UK and US figures is accepted. Each figure shows its basis, and a newer UK source is looked for at the yearly figures review.
- **Q72. Licences (§22.2).** S151's licence is the question in uk.md Q44, and the same answer serves both packs. S153 states no licence, and nothing rests on it: it is a cross-check only.
  - **Decided (lead, 2026-12-21):** the JST data is attributed, and the figures can go to testers. Agreement on the data's use is needed before the launcher release, not before testing (uk.md Q44).

**Implemented** in #614: the figures are in the US pack's cited defaults (`crates/juris-us/src/defaults.rs`) with this section as their source, under the yearly figures procedure (R4), as a first shipment, so no `revision` is raised. docs/07 §11.8 and §19 q12 now say every tier has a default with a stated basis. #614's tests make a household through Create with an account in each tier, project it with no `assumption_not_entered`, and run Monte Carlo.
