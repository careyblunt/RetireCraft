# US rule specification

**Part 1.** Issue #62. Part 1 covers the federal income tax structure and decumulation (§1–§6). Part 2 will cover the rest of docs/07 Appendix B (contributions, Social Security, property sales, windfalls, targets, IRMAA and Medicare, milestones, state tax) in sections numbered from §11, placed before the back matter. The shared back matter is §7 (Appendix E), §8 (where the traits fall short), §9 (open questions) and §10 (what the pack doesn't model). The numbering follows `docs/rules/uk.md`, so "§8 U1" and "§9 Q3" mean the same kind of thing in both specs.

**Contents.** §0 Sources · §1 The tax year, ages and dates · §2 Filing status · §3 Federal income tax · §4 Account kinds, how withdrawals are taxed, and access · §5 Required minimum distributions and Roth conversions · §6 On death: what a surviving spouse inherits · §7 Appendix E · §8 Seams · §9 Open questions · §10 What it doesn't model.

This is the cited source of truth for the US pack (docs/07 P4, R4, R21, Appendix B). It contains no code and no figures file. Every rule and figure carries a citation `[Sn]` to the source list in §0, with the section or page read. **Every source was read on 2026-12-02.** Nothing here is taken from memory, and eelozano's US rules (`vendor/eelozano/crates/`) were used only as a list of what to look up. Where a source could not be fetched, or a point could not be confirmed, the item is left open and listed in §9.

**Conventions**
- **†** marks an item that docs/07 Appendix B singles out, or one where a Verifier could easily go wrong. The lead reads every † item against its source (§16.2).
- **Model at 1.0** says which hook in docs/07 §6.1 (as now coded in `crates/core/src/juris.rs`) the rule belongs to, and what pack state it needs. **⚠ Seam** marks something the traits, as coded, seem unable to express. §8 collects them.
- **Law / proposed.** "Law" means an enacted statute, a final regulation, or IRS guidance that describes one. A proposal is not a scheduled change (§6.4) and is listed as an open question.
- **Years.** The US tax year is the calendar year (§1). "2026" means the tax year 2026. Figures are given for 2026 [S1] and for 2027, which the IRS published on 5 November 2026 [S2; S3].
- **Amounts.** "Taxable income" is adjusted gross income (AGI) less the standard deduction and the other deductions §63(b) allows to a person who does not itemise [S7 §63(b)]. Bracket limits are always limits on taxable income.
- **Rounding.** The statute rounds each *inflation increase* down to a multiple of $50 (or $25 where §3.3 says so) when the IRS sets a year's figures [S5 §1(f)(7); S7 §63(c)(7)(B)]. No rounding of tax itself was found for the rate schedules; the model computes tax in `f64` without rounding (P8). See §3.3 on the Tax Table, which does round in effect.
- **US federal works are public domain.** The rules are stated in our own words anyway; a few short phrases are quoted where the wording matters. No `ATTRIBUTION.md` row is needed.
- **How sources were read.** IRS PDFs were downloaded from irs.gov and read through `pdftotext`. Statutes were read on law.cornell.edu (LII), because every section page on uscode.house.gov returned "Page Not Found" on 2026-12-02 (the site said it was "operating in a temporary format" and was "current through Public Law 119-149 (November 23, 2026)"). Regulations were read on ecfr.gov. The Citation Checker should compare the LII text against uscode.house.gov when it is back (§9 Q15).

---

## 0. Sources

All read 2026-12-02. "Edition" is the date or year the document itself shows.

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
| S12 | 26 U.S.C. §72(t)(1), (2)(A), (3)(A), (6), (9) | https://www.law.cornell.edu/uscode/text/26/72 | LII |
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

**Not used, and why.** uscode.house.gov section pages returned "Page Not Found" (see Conventions). 26 U.S.C. §402(c)(9) (spousal rollover from an employer plan), §72(e)(8) (pro-rata recovery of basis), §1211(b)/§1212(b) (capital losses), 26 CFR 1.403(b)-6(e)(7) (aggregating 403(b) RMDs) and §1811 of the Social Security Act (the Medicare age that ends the HSA additional tax) were not read; where a rule depends on them the spec says so and relies only on what the IRS publication states. Pub. 590-A was downloaded but nothing in part 1 depends on it.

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
| 59½ (10% additional tax; Roth qualified distribution; 457(b) access) | "attains age 59½". No source read says how the half year is counted from a date of birth | [S12 §72(t)(2)(A)(i); S17 §408A(d)(2)(A)(i); S18 §457(d)(1)(A)(i)] |
| 55 (Rule of 55) | separation from service "in or after the year you reached age 55" (calendar year) | [S12 §72(t)(2)(A)(v); S31 "Separation from service"] |
| Applicable age for RMDs | the **calendar year** in which the person attains the age (§5.1) | [S22 (b)(1)] |
| RMD divisor | the person's age "as of the employee's birthday in the relevant distribution calendar year" | [S23 (c)(1)] |

**Model at 1.0.** The engine steps in months and stores the full date of birth (docs/07 §5.1). The 65 rules and the RMD rules are year-level and need no month convention. Only 59½ and the Rule of 55's age (which the IRS reads as a calendar-year test) bear on a month. For 59½ the pack must choose a convention; the proposal is the first month that begins on or after the date six calendar months after the 59th birthday, so access never opens early (§9 Q5).

---

## 2. Filing status †

### 2.1 The statuses the pack offers
- **Married filing jointly (MFJ).** A husband and wife may make a single joint return [S9 §6013(a)]. Their incomes, deductions and the joint rate table (§3.2) apply to the couple together.
- **Single** ("unmarried individuals other than surviving spouses and heads of households") [S1 Table 3; S2 Table 3].
- **Not offered at 1.0:** married filing separately, head of household, and qualifying surviving spouse (§2.3). docs/07 §15.3 already lists "filing statuses other than single and married filing jointly" as a limitation. Their 2026 and 2027 tables are in [S1] and [S2] if a later version adds them.

### 2.2 The year a spouse dies
- **Marital status** is determined at the close of the year, except that if a spouse dies during the year it is determined **as of the time of death** [S10 §7703(a)(1)]. So the survivor is married for the whole year of death [S26 "Spouse died during the year"].
- **A joint return for the year of death** may be made for both spouses, the deceased's taxable year being treated as running to the same end [S9 §6013(a)(2)], unless the survivor remarries before the end of that year [S9 §6013(a)(2); S26]. Who signs it (the executor, or the survivor where none is appointed) is in [S9 §6013(a)(3)] and does not change the tax.
- **The year of death is the last year** the survivor can file jointly with the deceased [S26 "Qualifying Surviving Spouse"].
- **Deductions in the year of death.** The decedent's standard deduction is what it would have been had they lived, except that the addition for age applies only if they were 65 or older at death [S26 "Decedent's final return", "Death of spouse"]. The same test applies to the senior deduction [S28 Schedule 1-A Part V example].

### 2.3 After the year of death: single, or qualifying surviving spouse
- **Qualifying surviving spouse (QSS)**, which uses the joint table and the joint standard deduction [S1 Table 1 and §4.14; S26], is available for the **two** tax years after the year of death, but only to a survivor who (a) could have filed jointly for the year of death, (b) has not remarried, and (c) maintains a home that is the main home of a **dependent son, stepson, daughter or stepdaughter**, paying over half its cost [S6 §2(a)(1)–(2); S26 "Eligibility rules"].
- Because condition (c) needs a dependent child, and dependants have no tax effect at 1.0 (docs/07 §5.8, §15.3), the pack can't test it. **At 1.0 the survivor files single from the tax year after the year of death.** For a survivor who would qualify, this overstates tax for two years. Listed in §10, and the choice is §9 Q6.

**Model at 1.0.** Scenario field (docs/07 §5.6): filing status, `Single` or `MarriedFilingJointly`, validated against the household (MFJ needs two people; §19 q10 on two unmarried people is still open, and two single returns is the natural reading). `tax` reads the status from pack state. `on_death` returns, in `SurvivorChanges::effects`, a change of status to `Single` (`SurvivorChanges` has no status field; the trait's doc comment says `on_death` decides "any change of filing status", and pack state is where it lives). `on_death` runs at the end of the period of death and its changes apply from the next period [juris.rs `on_death`], and the core keeps the deceased in `PeriodCtx::alive` for the period of death (`sim/period.rs`: alive means death on or after the period start). So the period of death is taxed jointly on both people's income, as the law requires. Pack state: `filing_status`.

---

## 3. Federal income tax

### 3.1 Income kinds, and how they map to `Character`
| Kind in law | `Character` (docs/07 §6.2) | Taxed as |
|---|---|---|
| Wages; pension and annuity payments; taxable retirement-account distributions; interest; rents; other ordinary income | `Earnings`, `DefinedBenefit`, `Annuity`, `PensionTaxable`, `Interest`, `Rental`, `Other(..)` | ordinary income, rate schedules (§3.2) |
| Qualified dividends | `Dividends` | part of "adjusted net capital gain" [S5 §1(h)(3)(B)], preferential rates (§3.5) |
| Dividends that are not qualified | `Other("us.ordinary_dividends")` if the pack splits them (§9 Q11) | ordinary |
| Long-term capital gain (asset held more than one year [S21 §1222(3)]) | `RealisedGain`; `PropertyGain` (part 2) | preferential rates (§3.5) |
| Social Security benefits | `StatePension` | partly taxable by the provisional-income rule (**part 2**); the taxable part is ordinary income |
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
- **2027 is a published year.** IR-2026-133 of 5 November 2026 announced Rev. Proc. 2026-35 [S3], and IRB 2026-48 prints it [S4]. The irs.gov PDF of the revenue procedure still has the placeholder "[Release Date, 2026]" in §1 [S2]; the news release gives the same 2027 figures for the brackets [S3]. See §9 Q4.

### 3.3 Indexing, rounding, and the Tax Table †
- **How the IRS indexes the brackets.** Each year's tables are the statutory tables in §1(j)(2) with the minimum and maximum of each band increased by a cost-of-living adjustment based on the chained CPI (C-CPI-U) for the twelve months to 31 August of the preceding year [S5 §1(f)(2)(A), (f)(3), (f)(6), (j)(3)(B)]. The base year is 2016, except that for the end of every band above 12% and the start of every band above 22% it is 2017 [S5 §1(j)(3)(B)(i)]. Each increase is rounded **down** to a multiple of **$50**; for single filers (unmarried, not a surviving spouse or head of household) the multiple is **$25** [S5 §1(f)(7), (j)(3)(B)(ii)].
- **What the model does past 2027.** It indexes each figure from the last known year by the scenario's price level and rounds down to that figure's step (docs/07 §6.4): $50 for joint figures, $25 for single bracket limits. This is close to, not the same as, the statute, which indexes from a fixed base year each time; a Verifier comparing an indexed year with a later IRS table should expect small differences.
- **The Tax Table.** A return with taxable income under $100,000 takes its tax from the Tax Table, and the worksheet in §3.5 does the same for its ordinary part [S28 line 16; QDCG worksheet lines 22 and 24]. The Table gives one amount for each $50 band (for example joint taxable income of $25,300 to $25,350 gives $2,562 for 2025 [S28 p. 68]), so a filed return can differ from the rate schedule by a few dollars. **The model uses the rate schedule for every income** (as the Tax Computation Worksheet does at $100,000 and above). A Verifier must compute expected values from the schedule, not read them from the Tax Table.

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
- Capital losses (a negative `RealisedGain`, allowed by seam change C9) are set against gains, and the rules for an excess loss (§1211(b), §1212(b)) were not read. They belong with property sales in part 2 (§9 Q14).

### 3.6 The temporary deduction for seniors †
**Law, for 2025 to 2028.** Public Law 119-21 §70103 added a deduction for taxable years beginning before 1 January 2029 [S8 §151(d)(5)(C)(i)], effective for taxable years beginning after 31 December 2024 [S8, note to §70103(c)].
- **Amount.** $6,000 for each **qualified individual**: the taxpayer if they have attained 65 before the close of the year, and on a joint return the spouse on the same test [S8 (C)(i)–(ii)].
- **Phase-out.** Each $6,000 is reduced (not below zero) by **6%** of modified AGI above **$75,000**, or **$150,000** on a joint return [S8 (C)(iii)(I)]. Schedule 1-A works it once and enters the same reduced amount for each qualified spouse, so on a joint return with two qualified people the total falls by 12% of the excess [S29 lines 37–43]. It is gone at $175,000 single and $250,000 joint.
- **Modified AGI** is AGI plus foreign exclusions that the model never has [S8 (C)(iii)(II); S29 Part I], so for the model MAGI = AGI. AGI includes the taxable part of Social Security (part 2).
- **Conditions.** A valid Social Security number for each qualified individual [S8 (C)(iv)]; and a married taxpayer must file jointly [S8 (C)(v)]. The model assumes every person has one, and only offers single and joint (§2.1).
- **It is not part of the standard deduction.** It is a separate deduction in arriving at taxable income for a non-itemiser [S7 §63(b)(2) "the deduction for personal exemptions provided in section 151"], available whether or not the person itemises [S27 tip], and it adds to the age-65 addition [S27].
- **Not indexed.** The $6,000, $75,000 and $150,000 are fixed in the statute [S8], and Rev. Proc. 2026-35 doesn't list it [S2; S3 says only that its personal-exemption figure "does not include the senior deduction"].
- **Dates of birth.** The IRS states eligibility for 2026 as "born before January 2, 1962" [S29 lines 42a–42b], which is §1.2's rule.
- **Year of death.** A spouse who died in the year qualifies only if 65 at death [S28, Schedule 1-A Part V example].

**Advice: model it.** It is law for three of the plan years that matter most to a user retiring now, it is a few lines in `tax`, and in its phase-out each extra dollar of MAGI removes 6 cents of deduction per qualified person, so the marginal rate is the bracket rate × 1.06 (one qualified person) or × 1.12 (two), for example 22% × 1.12 = 24.64% between $150,000 and $250,000 of joint MAGI. A bracket-filling conversion needs to see that. A `ScheduledChange { from_tax_year: 2029, figure: senior_deduction, value: 0 }` ends it, citing [S8]. The lead decides (§9 Q2).

### 3.7 The net investment income tax (NIIT) †
**Law, permanent.** An individual owes, in addition to income tax, **3.8%** of the lesser of (a) net investment income, and (b) modified AGI over the threshold [S11 §1411(a)(1)].
- **Threshold:** **$250,000** for a joint return or a surviving spouse; **$200,000** for any other individual other than married filing separately ($125,000) [S11 §1411(b); S30]. **Not indexed:** §1411 contains no adjustment [S11].
- **Net investment income** is interest, dividends, annuities, royalties and rents (outside an active trade or business), and net gain from disposing of property, less allocable deductions [S11 §1411(c)(1)]. It **excludes any distribution** from a plan or arrangement under §401(a), §403(a), §403(b), §408, §408A or §457(b) [S11 §1411(c)(5)], so 401(k), 403(b), 457(b) and IRA withdrawals and Roth conversions are not investment income, though they raise MAGI.
- **MAGI** is AGI plus a foreign-exclusion adjustment the model never has [S11 §1411(d)].

**Mapping.** NII = `Interest` + `Dividends` (all) + `RealisedGain` + the taxable part of `PropertyGain` (part 2) + `Rental` + `Other("us.ordinary_dividends")`. Not NII: `Earnings`, `DefinedBenefit`, `PensionTaxable`, `StatePension`, and `Annuity` (at 1.0 an annuity comes only from a pre-tax account, docs/07 §7.11, so it is a plan distribution). Rental is assumed passive (§10).

**Advice: model it.** It is short, its thresholds are fixed, and a retiree with a large taxable account crosses it. Its marginal effect on `PensionTaxable` income is +3.8 points whenever 0 < MAGI − threshold < NII, because a pension withdrawal raises MAGI though it is not NII. The lead decides (§9 Q3).

### 3.8 Computing the tax: the order of operations for a Verifier
For one tax year *y*, after the period's streams, withdrawals and conversions are settled. For a joint return, add both people's amounts; for single, one person's.

1. **Ordinary income** *OI* = `Earnings` + `DefinedBenefit` + `Annuity` + `PensionTaxable` + `Interest` + `Rental` + `Other(..)`.
2. **Preferential income**: *QD* = `Dividends` (all, unless §9 Q11 decides otherwise); *G* = `RealisedGain` + taxable `PropertyGain`, netted (losses: part 2).
3. **Taxable Social Security** *S* from `StatePension` by the provisional-income rule (**part 2**).
4. **AGI** = *OI* + *S* + *QD* + max(*G*, loss limit from part 2). **MAGI** = AGI.
5. **Standard deduction** *SD* = basic(status) + (number of 65+ people on the return) × additional(status) (§3.4).
6. **Senior deduction** *SR* = (number of qualified individuals) × max(0, $6,000 − 0.06 × max(0, MAGI − $75,000 or $150,000)) for *y* ≤ 2028; zero from 2029 (§3.6).
7. **Taxable income** *TI* = max(0, AGI − *SD* − *SR*). (Flooring at zero is the model's convention; the worksheet's own lines floor its intermediate amounts the same way [S28].)
8. **Regular tax** by the §3.5 worksheet, with the §3.2 schedule for the status and year.
9. **NIIT** = 0.038 × min(NII, max(0, MAGI − threshold)) (§3.7).
10. **Total federal tax** = 8 + 9. The 10% (or 20%, 25%) additional taxes on early withdrawals are reported by the core apart from tax (`Access::Penalised`, §4.3). No credits are modelled. State tax is part 2.

**Stub period.** docs/07 §7.7: without year-to-date facts the pack scales the bands, the standard deduction, the senior deduction's thresholds and amounts, and the NIIT threshold by `PeriodCtx::fraction`, and raises `stub_year_prorated`; with them, it uses the full year's figures with those amounts counted first. US law has no proration; this is a modelling convention.

**Margins.** `marginal_rate` is the finite difference of steps 1–9 for a small rise in `PensionTaxable`; under joint filing both people carry the same margin (`TaxResult::margins`, income.rs). It includes the gains push (§3.5), the senior phase-out (§3.6), NIIT (§3.7) and, in part 2, the Social Security torpedo. `next_threshold` is the distance to the next change in that rate, including the points where *Z*, *F*, the phase-out limits and the NIIT threshold bite.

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
Whether an HSA withdrawal is tax-free depends on what it pays for. The model's spending has no medical tag, so `characterise` can't know. eelozano assumed HSA money pays qualified medical expenses. **Proposal at 1.0:** the same assumption (withdrawals `TaxFree`, access `Open`), stated on the limitations list; the alternative is to treat every HSA withdrawal as non-medical (income, +20% before 65), which overstates tax for most users. **⚠ Seam (minor), §8 U2.** The lead decides (§9 Q9).

### 4.3 Access: 59½, the 10% additional tax, the Rule of 55, 457(b) †
**The 10% additional tax.** A taxpayer who receives an amount from a **qualified retirement plan** owes an extra **10% of the part of it that is includible in gross income** [S12 §72(t)(1)]. "Qualified retirement plan" here means a §401(a) plan, a §403(a) annuity plan, a §403(b) contract, or an IRA (account or annuity) [S13 §4974(c)].

**Exceptions in scope** [S12 §72(t)(2)(A)]:
- on or after the day the person attains **59½** [(i)];
- to a beneficiary or the estate after the death of the employee [(ii)] (§6.3);
- **Rule of 55:** to an employee after **separation from service after attaining 55** [(v)]. The IRS reads this as separation in or after the **calendar year** in which the person reaches 55, and gives the example of a person who left at 49 and took a distribution in the year they reached 55, who doesn't qualify [S31 "Separation from service"]. It does **not** apply to an IRA [S12 §72(t)(3)(A)], so money rolled to an IRA loses it.
- Other exceptions (disability, substantially equal periodic payments, medical expenses, and the rest of the list) are not modelled (§10). The age-50 rule for qualified public safety employees [S12 §72(t)(10); S31] is not modelled.

**457(b).** A governmental 457(b) plan is not a "qualified retirement plan" in §4974(c)'s list [S13], so the 10% additional tax doesn't apply to it, except to amounts rolled into it from a qualified plan or IRA [S12 §72(t)(9)] (not modelled). But **the plan itself may not pay** before the calendar year the participant attains 59½ (governmental plans), severance from employment, or an unforeseeable emergency [S18 §457(d)(1)(A)].

**401(k) in-service limits.** Elective deferrals in a 401(k) may not be distributed before severance from employment, death, disability, hardship, or, in a profit-sharing or stock bonus plan, 59½ [S14 §401(k)(2)(B)(i)]. Whether a particular plan pays in service is the plan's rule. See §9 Q8.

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

- The owner's retirement month is `PersonPolicy::retirement` in the `Plan`, which the pack reads in `prepare` (`plan.rs` `PlanPerson`). `access` gives one answer per account per period, so "from the period after retirement" means from the period that contains the month after the retirement month; withdrawals earlier in that period (while still working) are then treated as after separation. With yearly periods this is a small overstatement of access in the year of retirement only. The law looks at separation from the employer that sponsors **that** plan; the model has one retirement date per person (§10).
- `Access::Penalised { rate }` is charged by the core on the **gross** withdrawal and reported apart from tax (`solve.rs`: `penalty_rate`; `projection.rs`: "Penalties paid on access before an account opens"). For a fully taxable traditional account the includible part is the whole amount, so this matches §72(t)(1).
- A milestone for 59½ is in Appendix B's list; part 2 writes the milestone section, and it must agree with this table (docs/07 §6.1).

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
| **1959** | **not settled** (below) |
| 1 January 1960 or later | 75 |

- **Born in 1959 †.** The statute says the applicable age is 73 for a person who "attains age 72 after December 31, 2022, and age 73 before January 1, 2033", and 75 for a person who "attains age 74 after December 31, 2032" [S14 §401(a)(9)(C)(v)(I)–(II)]. A person born in 1959 attains 73 in 2032 and 74 in 2033, so both clauses describe them. The final regulation leaves the paragraph for them **"[Reserved]"** [S22 (b)(2)(v)]. No enacted fix was found. This is §9 Q1, and the pack must not choose without the lead.
- **Required beginning date (RBD).** For an IRA (including SEP and SIMPLE IRAs): **1 April** of the year after the year the owner attains the applicable age [S25 (b)(1)(i)]. For a 401(k), 403(b) or governmental 457(b): 1 April after the **later** of that year and the year the employee **retires from the employer maintaining the plan**, except that a 5% owner of a non-governmental employer's plan uses the age year only, and a plan may choose the age year for everyone [S14 §401(a)(9)(C)(i); S22 (b)(1), (b)(3)–(4); S31 "Required beginning date"].
- **Kinds with lifetime RMDs:** traditional 401(k)/403(b), governmental 457(b), traditional, SEP and SIMPLE IRAs. **Not** a Roth IRA during the owner's life [S25 (b)(1)(ii)], and **not** a designated Roth account (Roth 401(k)) before death [S15 §402A(d)(5)]; its balance is left out of the plan's RMD base [S23 (b)(3)]. An HSA and taxable accounts have none.

### 5.2 How much †
- **Amount** for a distribution calendar year = the account balance at **31 December of the previous year** ÷ the **applicable denominator** [S23 (a)(1), (b)(1); S25 (b)(2)]. It never exceeds the balance [S23 (a)(1)].
- **Denominator** = the Uniform Lifetime Table entry for the owner's age on their birthday in that year [S23 (c)(1)], unless the sole beneficiary is a spouse **more than 10 years younger**, when the Joint and Last Survivor Table applies [S23 (c)(2)] (not modelled at 1.0, §9 Q7).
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
- **Proposal at 1.0:** take every RMD in its own calendar year, including the first. The April deferral is not modelled (§10). It is a timing choice that can only move income between two years, and modelling it needs a scenario decision per person. The lead decides (§9 Q10).
- **The plan's first period (docs/07 §19 q19, decision 5).** The model takes an RMD in period 0, from the prior year-end balance the user enters (`UsAccountFacts::prior_year_end_balance`), or failing that from the account's observation with the warning `us.rmd_prior_balance_estimated`. This is the right legal answer, because the RMD is due for the year whether or not the plan has a previous period.
- **A stub first period.** The RMD is an annual amount owed by 31 December, not a rate per month; the law has no proration. **Proposal:** the full year's RMD in a stub period, less any distribution year-to-date facts record, not scaled by `fraction` (§9 Q12). eelozano prorated by the period's share of a year.

**Model at 1.0.** `required_withdrawals(ctx, accts)`: for each owner alive in the period and each RMD kind, from the first distribution calendar year (the applicable-age year; for a plan account, the later of that and the owner's retirement year, if the user marks the plan as one that allows the later date, §9 Q13): balance at the previous 31 December ÷ divisor. IRAs per owner as a total, taken pro rata across their IRAs (eelozano's choice; the law lets any IRA pay it); plan accounts each separately. `end_period` records each pre-tax account's closing balance in pack state as the next year's prior balance (seam change C2, `docs/seam-walkthrough.md` case 10). Pack state: `prior_year_end[account]`. The milestone "start of required withdrawals" (Appendix B) is the January of the first distribution calendar year (part 2).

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
- **Taxable account.** The survivor's basis is the **fair market value at the date of death** [S20 §1014(a)(1)].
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
| Taxable | `Retitle { owner: survivor, kind: us.taxable, cost_basis: Some(closing balance) }` | basis stepped up to value at death (seam change C8) |
| Savings | `MoveInto(survivor's savings)` or `Retitle` | no tax |

Effects: filing status becomes `Single` from the next tax year (§2.3); `prior_year_end` for each retitled pre-tax account is that account's closing balance, so the survivor's RMD next year uses it with the survivor's own age and divisor (§5.2). The deceased's RMD for the year of death was already taken in that period (step 4 runs while the deceased is in `ctx.alive`). Pack state: as §2 and §5.

### 6.3 The simplification, and its warning
Treating every account as the survivor's own is the IRS's usual case, and is exact for a survivor aged 59½ or more. For a **survivor under 59½** it is not the best choice in law: as a beneficiary they could withdraw with no 10% additional tax [S12 §72(t)(2)(A)(ii)], and a 457(b) or a 401(k) left in the plan keeps its own access rules. **Proposal:** at 1.0 retitle as above and raise `us.inherited_as_own_under_59_half` naming the account, so the user knows the result overstates the additional tax; an inherited-account kind (penalty-free, beneficiary RMDs) is first on the US inherited-accounts list after 1.0. The lead decides (§9 Q16).

---

## 7. How this spec maps onto Appendix E

| Case | Expressible? | Note |
|---|---|---|
| 9. A Roth conversion to a bracket, tax paid from a chosen account | Yes | `FillTarget { target: us.top_of_12, person: None }` under joint filing (target scope `Household`). `target_room` is the room in **ordinary** taxable income below the top of the 12% band: top − (*TI* − *A*) from §3.5, not top − *TI*, because preferential income sits above it. Converting into that room can also push gains from 0% to 15% when *Z* is below the band top, which the "extra tax" line will show (§3.5). `characterise_conversion` → `PensionTaxable`; no penalty (§5.4) |
| 10. A required withdrawal in the first period | Yes | §5.3. The full year's amount, also in a stub (§9 Q12) |
| 11. A move between states | Part 2 | State tax is part 2 |
| 12. A stub first period with and without year-to-date facts | Yes for income tax (§3.8); the RMD is not prorated (§5.3) | Year-to-date distributions must reduce the period-0 RMD |
| 6 (with the US pack). Death with a surviving partner | Yes, with a warning under 59½ | §6.2, §6.3 |
| 13–19 (events) | Not affected by part 1, except 17 and 18 (property sales, part 2) and 19 (milestones, part 2) | |

---

## 8. Where the §6 traits seem unable to express a rule

Checked against the traits and types as coded in `crates/core/src/juris.rs`, `income.rs`, `solve.rs` and `model/` on 2026-12-02, not only against docs/07.

- **U1. An additional tax on only part of a withdrawal.** `Access::Penalised { rate }` is one rate on the gross amount, applied by the solver (`solve.rs` `penalty_rate`). §72(t) charges 10% of the part **includible in gross income** [S12 §72(t)(1)]. For a traditional account with no basis the two agree. For a Roth IRA or Roth 401(k) before 59½ the includible part is zero until the contribution basis is used up and then the whole excess [S17 §408A(d)(4)(B)], so the share depends on the amount drawn, which `access` doesn't see. The HSA's 20% is on the includible part too [S19 §223(f)(4)]. Options: (a) let `IncomeParts` carry an additional-tax amount (or a part with a dedicated `Character` the core charges at a rate rather than taxing); (b) let `access` return a rate together with a tax-free allowance for the period ("the first $B is penalty-free"); (c) at 1.0 treat a Roth account before 59½ as `Closed` beyond its tracked basis, which understates access but never understates tax, and list it.
- **U2. No medical tag on spending.** An HSA withdrawal's tax depends on whether it pays qualified medical expenses [S19 §223(f)(1)–(2)]; spending carries no such tag (§4.2). Not a trait change if the lead accepts the eelozano assumption (§9 Q9).
- **U3. Qualified and ordinary dividends share one `Character`.** Expressible without a seam change: `characterise_growth` can return the non-qualified share as `Character::Other("us.ordinary_dividends")` (income.rs allows pack characters), from a fact on the account. Listed so the pack issue decides (§9 Q11).
- **U4. Short-term gains.** `RealisedGain` carries no holding period. A limitation, not a trait change (§10).
- **U5. The separation that the Rule of 55 and the plan RBD look at is per employer.** The model has one retirement month per person (`PersonPolicy::retirement`), which `prepare` can read. Expressible as an approximation; a per-account "separated from this employer" date would be pack data on the account if wanted (§9 Q13).
- **U6. Filing status has no field in `SurvivorChanges`.** It goes through `effects` into pack state, which the trait's doc comment allows. Expressible; noted so the pack's state view shows it ("filing status: single from 2031").
- **U7. Inherited accounts as a beneficiary.** Expressible later with `Succession::Retitle` to an inherited kind (as the UK's `uk.beneficiary_drawdown`); not needed at 1.0 if the lead accepts §6.3.

---

## 9. Open legal questions for the lead

- **Q1. RMD age for people born in 1959 †.** The statute's two clauses both describe them (73 and 75) [S14 §401(a)(9)(C)(v)]; the final regulation reserves the paragraph [S22 (b)(2)(v)]; no enacted fix was found. 73 is the earlier (safe for a penalty, worse for tax deferral); 75 is the later. Which does the pack use, and with what warning?
- **Q2. The deduction for seniors (2025–2028).** Law [S8]. The Researcher advises modelling it, with a scheduled change to zero from 2029 (§3.6). Model or list?
- **Q3. The net investment income tax.** Law, permanent, fixed thresholds [S11]. The Researcher advises modelling it (§3.7). Model or list?
- **Q4. Is 2027 a built-in year now?** The figures are published [S2; S3; S4], but the irs.gov PDF of Rev. Proc. 2026-35 still says "as in effect on [Release Date, 2026]" [S2], while IRB 2026-48 says 5 November 2026 [S4]. The Citation Checker should read the tables in the IRB text itself before the 2027 figures ship.
- **Q5. Counting 59½ in months.** No source read defines how the half year is counted. Proposed: access opens in the first month starting on or after the date six calendar months after the 59th birthday (§1.2).
- **Q6. Qualifying surviving spouse.** Needs a dependent child [S6 §2(a)(1)(B)], which the pack can't test at 1.0. Proposed: single from the year after death, listed (§2.3). Or let the user mark "survivor will have a dependent child" as a scenario fact and apply QSS for two years?
- **Q7. Spouse more than 10 years younger.** The Joint and Last Survivor Table then gives a smaller RMD [S23 (c)(2)]. The pack knows both dates of birth but not the beneficiary designation. Model it (assuming the spouse is sole beneficiary, as §6 does), or list it?
- **Q8. In-service withdrawals from 401(k) and 457(b) plans.** The statute stops a 457(b) paying before severance or 59½ [S18 §457(d)(1)(A)] and a 401(k) paying deferrals before severance, hardship or (profit-sharing plans) 59½ [S14 §401(k)(2)(B)]; the rest is plan rules. Proposed: 457(b) `Closed` while working and under 59½; 401(k) `Penalised` while working and under 59½ (as if the plan pays), listed. Or `Closed` for both?
- **Q9. HSA withdrawals.** Assume they pay qualified medical expenses (tax-free), as eelozano does, or tax them as non-medical (income plus 20% before 65)? (§4.2, §8 U2.)
- **Q10. The April 1 deferral of the first RMD.** Proposed: not modelled; each RMD is taken in its own year (§5.3).
- **Q11. Qualified dividends.** Treat every dividend from a taxable account as qualified, or carry a "qualified share" on the account (default 100%) and tax the rest as ordinary (§8 U3)?
- **Q12. RMD in a stub first period.** Proposed: the full year's RMD less year-to-date distributions, not prorated (§5.3). eelozano prorated it.
- **Q13. Employer-plan RMDs while still working.** The RBD is the later of the age year and the year the employee retires from that employer [S22 (b)(1)]. Use the person's retirement month for every plan account (U5), or ignore the exception and start plan RMDs at the applicable age, as for IRAs?
- **Q14. Capital losses** (§1211(b), §1212(b)) were not read. Part 2 takes them with property sales; confirm.
- **Q15. Statute text.** uscode.house.gov was unavailable, so every section of the Code was read on LII (§0). The Citation Checker should confirm that no law after Pub. L. 119-21 amended §§1, 63, 151, 401(a)(9), 1411 or 72(t) (uscode.house.gov said it was current through Pub. L. 119-149 of 23 November 2026).
- **Q16. Inherited accounts for a survivor under 59½.** Accept "treat as own" with a warning at 1.0 (§6.3), or add an inherited-IRA kind (no 10% additional tax, beneficiary RMDs)?

---

## 10. What it doesn't model

The pack lists these on the Figures screen and in reports (docs/07 §15.3). Each names where the rule is. The items in docs/07 §15.3's "both packs" list and its US list (FICA, ACA subsidies, spousal benefits while both are alive, IRMAA beyond a warning, Medicare premiums beyond an expense, states outside the verified set, filing statuses other than single and joint) apply too and aren't repeated. Part 2 adds its own.

**Filing and deductions**
- Head of household, married filing separately, and qualifying surviving spouse (the survivor files single from the year after death) (§2.3, §9 Q6).
- Itemised deductions, and the addition to the standard deduction for blindness (§3.4).
- The Tax Table's $50 bands: tax is computed by the rate schedule at every income (§3.3).
- Credits of every kind, and the alternative minimum tax.
- The seniors deduction from 2029 (it ends by law), and its SSN condition (assumed met) (§3.6).

**Income**
- Short-term capital gains: every realised gain is long-term (§3.1, §8 U4).
- Non-qualified dividends, unless the pack adopts a qualified share (§9 Q11).
- Collectibles and unrecaptured §1250 gain (the 25% and 28% rates of §1(h)) (§3.5).
- Rental income as anything but passive for the NIIT (§3.7).

**Retirement accounts**
- After-tax (nondeductible) basis in a traditional IRA or plan, and the pro-rata rule (§4.1, §5.4).
- The Roth five-year periods: qualified-distribution periods are assumed met, and the five-year clock on conversions is not modelled (§4.1, §5.4).
- The SIMPLE IRA's 25% rate in the first two years, and its two-year bar on conversion (§4.3, §5.4).
- Exceptions to the 10% additional tax other than 59½, death and the Rule of 55: disability, substantially equal periodic payments, medical expenses, first home, education, the public-safety age 50, and the rest (§4.3).
- Separation from a particular employer: the Rule of 55 and the plan RBD use the person's one retirement date (§4.3, §8 U5).
- Plan rules on in-service withdrawals beyond the statutory minimum (§4.3, §9 Q8).
- Amounts rolled into a 457(b) from other plans, and non-governmental 457(b) plans (§4.3).
- HSA withdrawals for anything other than qualified medical expenses, unless the lead decides otherwise (§4.2, §9 Q9).

**Required minimum distributions**
- The deferral of the first RMD to 1 April of the next year (§5.3, §9 Q10).
- The Joint and Last Survivor Table for a much younger spouse (§5.2, §9 Q7).
- How the IRS lets several IRAs' RMDs be taken from any one: the model takes them pro rata (§5.2); 403(b) aggregation (§5.2).
- Qualified charitable distributions and qualifying longevity annuity contracts.
- The excise tax on a missed RMD: the model never misses one (§5.2).

**Death**
- Beneficiary designations: the surviving spouse is assumed to be the sole beneficiary of everything (§6).
- Inherited accounts kept as a beneficiary: the survivor treats each as their own, with a warning under 59½ (§6.3, §9 Q16).
- Estate and gift tax, and community property.
