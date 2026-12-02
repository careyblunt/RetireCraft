# UK rule specification

**Part 1: decumulation and the income tax structure.** Issue #9, first of two PRs. Part 2 is listed at the end (§11).

This is the cited source of truth for the UK pack (docs/07 P4, R4, R21, Appendix C). It contains no code and no figures file. Every rule and figure carries a citation `[Sn]` to the source list in §0, with the section or paragraph read. **Every source was read on 2026-12-02.** Nothing here is taken from memory. Where a source could not be fetched, or a point could not be confirmed, the item is left open and listed in §9.

**Conventions**
- **†** marks an item that docs/07 Appendix C flags for particular care. The lead reads every † item against its source (§16.2).
- **Model at 1.0** says which hook in docs/07 §6.1 the rule belongs to, and what pack state it needs. **⚠ Seam** marks something the §6 traits seem unable to express as written. §8 collects them.
- **Law / proposed.** "Law" means enacted legislation, or HMRC guidance describing enacted legislation. "Proposed" means announced (for example in Budget 2026) but not law on 2026-12-02. Proposed items are **not** scheduled changes (§6.4) and are listed as open questions.
- **Amounts.** "Taxable income" means income after allowances (ITA 2007 s.23 Step 3). Band limits below are always limits on taxable income. gov.uk's tables that show bands as total income (for example "£12,571 to £50,270") assume the standard personal allowance, which is wrong above £100,000; a Verifier must use the limits on taxable income.
- **Rounding.** The only statutory rounding found for part 1 is the personal allowance after the taper, rounded **up** to a whole pound [S12 s.35(3)]. No rounding rule for tax itself was read; the model computes tax in `f64` without rounding (P8).
- **Open Government Licence.** Rules are stated in our own words. One phrase of legislation is quoted, in §5.2, because its exact wording matters; it carries the attribution statement and an `ATTRIBUTION.md` row (R24). Rates and thresholds are facts and are cited, not quoted.

---

## 0. Sources

All read 2026-12-02. "Updated" is the date the page itself shows, where it shows one.

| Id | Document | URL | Updated |
|---|---|---|---|
| S1 | Income Tax Act 2007 (ITA 2007) s.4, tax year | https://www.legislation.gov.uk/ukpga/2007/3/section/4 | revised text |
| S2 | ITA 2007 s.10, basic, higher and additional rates; basic and higher rate limits | https://www.legislation.gov.uk/ukpga/2007/3/section/10 | no outstanding effects |
| S3 | ITA 2007 s.11A, Scottish rates | https://www.legislation.gov.uk/ukpga/2007/3/section/11A | no outstanding effects |
| S4 | ITA 2007 s.12, starting rate for savings | https://www.legislation.gov.uk/ukpga/2007/3/section/12 | amended to 18/03/2026 |
| S5 | ITA 2007 s.12A, savings nil rate | https://www.legislation.gov.uk/ukpga/2007/3/section/12A | no outstanding effects |
| S6 | ITA 2007 s.12B, savings allowance | https://www.legislation.gov.uk/ukpga/2007/3/section/12B | amended to 18/03/2026 |
| S7 | ITA 2007 s.13A, dividend nil rate | https://www.legislation.gov.uk/ukpga/2007/3/section/13A | no outstanding effects |
| S8 | ITA 2007 s.16, savings and dividend income as the highest part | https://www.legislation.gov.uk/ukpga/2007/3/section/16 | amended to 2026 |
| S9 | ITA 2007 s.21, indexation of limits | https://www.legislation.gov.uk/ukpga/2007/3/section/21 | amended to 18/03/2026 |
| S10 | ITA 2007 s.23, calculation of liability | https://www.legislation.gov.uk/ukpga/2007/3/section/23 | version 20/03/2025 |
| S11 | ITA 2007 s.25, reliefs and allowances at Steps 2 and 3 | https://www.legislation.gov.uk/ukpga/2007/3/section/25 | amended to 18/03/2026 |
| S12 | ITA 2007 s.35, personal allowance | https://www.legislation.gov.uk/ukpga/2007/3/section/35 | no outstanding effects |
| S13 | ITA 2007 s.57, indexation of allowances | https://www.legislation.gov.uk/ukpga/2007/3/section/57 | no outstanding effects |
| S14 | ITA 2007 s.58, adjusted net income | https://www.legislation.gov.uk/ukpga/2007/3/section/58 | amended to 18/03/2026 |
| S15 | Finance Act 2021 s.5, basic rate limit and personal allowance (as amended) | https://www.legislation.gov.uk/ukpga/2021/26/section/5 | amended to 18/03/2026 |
| S16 | Finance Act 2026 (c. 11), as enacted: the date line "[18th March 2026]" (the page does not label it Royal Assent), ss.1–3 | https://www.legislation.gov.uk/ukpga/2026/11/enacted | — |
| S17 | Finance Act 2026 s.4, dividend ordinary and upper rates | https://www.legislation.gov.uk/ukpga/2026/11/section/4/enacted | — |
| S18 | Finance Act 2026 s.5, savings rates 2027-28 | https://www.legislation.gov.uk/ukpga/2026/11/section/5/enacted | — |
| S19 | Finance Act 2026 s.6, property income rates (inserts new ITA 2007 ss.6D, 11CA, 11CB, 16A and 17A, and new subsection s.25(3A)) | https://www.legislation.gov.uk/ukpga/2026/11/section/6/enacted | — |
| S20 | Finance Act 2026 s.7, property rates 2027-28 | https://www.legislation.gov.uk/ukpga/2026/11/section/7/enacted | — |
| S21 | Finance Act 2026 s.8 and Schedule 2, Scottish and Welsh property rates | https://www.legislation.gov.uk/ukpga/2026/11/section/8/enacted ; https://www.legislation.gov.uk/ukpga/2026/11/schedule/2/enacted | — |
| S22 | Finance Act 2026 s.10, basic rate limit and personal allowance 2028-29 to 2030-31 | https://www.legislation.gov.uk/ukpga/2026/11/section/10/enacted | — |
| S23 | Finance Act 2026 contents; s.70 and s.71 (pensions and inheritance tax) | https://www.legislation.gov.uk/ukpga/2026/11/contents ; https://www.legislation.gov.uk/ukpga/2026/11/section/70/enacted ; https://www.legislation.gov.uk/ukpga/2026/11/section/71/enacted | — |
| S24 | HMRC, "Income Tax rates and allowances for current and previous tax years" | https://www.gov.uk/government/publications/rates-and-allowances-income-tax/income-tax-rates-and-allowances-current-and-past | 6 April 2026 |
| S25 | gov.uk, "Income Tax rates and Personal Allowances" | https://www.gov.uk/income-tax-rates | none shown |
| S26 | gov.uk, "Scottish Income Tax" and "How it works" | https://www.gov.uk/scottish-income-tax ; https://www.gov.uk/scottish-rate-income-tax/how-it-works | none shown |
| S27 | gov.uk, "Welsh Income Tax" | https://www.gov.uk/welsh-income-tax | none shown |
| S28 | Scottish Government, "Scottish Income Tax 2026 to 2027: technical factsheet" | https://www.gov.scot/publications/scottish-income-tax-technical-factsheet/ | published 13 January 2026 |
| S29 | Scottish Government, "Scottish Rate Resolution 2026 to 2027: draft motion", page 2 | https://www.gov.scot/publications/scottish-rate-resolution-2026-2027-draft-motion-explanatory-note/pages/2/ | published 13 January 2026 |
| S30 | Scotland Act 1998 s.80D, Scottish taxpayers | https://www.legislation.gov.uk/ukpga/1998/46/section/80D | — |
| S31 | HMRC Scottish Taxpayer Technical Guidance STTG1000, STTG2000 | https://www.gov.uk/hmrc-internal-manuals/scottish-taxpayer-technical-guidance/sttg1000 ; https://www.gov.uk/hmrc-internal-manuals/scottish-taxpayer-technical-guidance/sttg2000 | 16 December 2021 |
| S32 | HM Treasury/HMRC, "Budget 2026 — Overview of tax legislation and rates (OOTLAR)", chapters 1–2 | https://www.gov.uk/government/publications/budget-2026-overview-of-tax-legislation-and-rates-ootlar/budget-2026-overview-of-tax-legislation-and-rates-ootlar | "Updated 5 November 2026" in the page header (re-read 2026-12-02; not in the body text) |
| S33 | "Budget 2026 OOTLAR, Annex A: rates and allowances" | https://www.gov.uk/government/publications/budget-2026-overview-of-tax-legislation-and-rates-ootlar/annex-a-rates-and-allowances | 5 November 2026 |
| S34 | HMRC policy paper, "Income Tax — changes to tax rates for property and savings income" | https://www.gov.uk/government/publications/income-tax-changes-to-tax-rates-for-property-and-savings-income/income-tax-changes-to-tax-rates-for-property-and-savings-income | published 29 October 2026 |
| S35 | HM Treasury, "Pension Tax Allowance explainer" | https://www.gov.uk/government/publications/pension-tax-allowance-explainer/pension-tax-allowance-explainer | published 28 October 2026 |
| S36 | Finance Act 2004 (FA 2004) s.279(1), "normal minimum pension age" | https://www.legislation.gov.uk/ukpga/2004/12/section/279 | substituted 24.2.2022 |
| S37 | HMRC Pensions Tax Manual (PTM) PTM062100, pension age | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062100 | 30 November 2026 |
| S38 | PTM062215, protected pension age: right to take benefits before 57 | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062215 | 30 November 2026 |
| S39 | PTM171000, lump sum allowance | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm171000 | 30 November 2026 |
| S40 | PTM172000, lump sum and death benefit allowance | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm172000 | 30 November 2026 |
| S41 | PTM173000, relevant benefit crystallisation events | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm173000 | 30 November 2026 |
| S42 | PTM174100, transitional rules: lump sum allowance availability | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm174100 | 30 November 2026 |
| S43 | PTM174200, transitional rules: LSDBA availability | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm174200 | 30 November 2026 |
| S44 | Income Tax (Earnings and Pensions) Act 2003 (ITEPA 2003) s.637P, lump sum allowance | https://www.legislation.gov.uk/ukpga/2003/1/section/637P | text to 2 December 2026 |
| S45 | ITEPA 2003 s.637Q, availability of lump sum allowance | https://www.legislation.gov.uk/ukpga/2003/1/section/637Q | text to 2 December 2026 |
| S46 | ITEPA 2003 s.637R, lump sum and death benefit allowance | https://www.legislation.gov.uk/ukpga/2003/1/section/637R | — |
| S47 | PTM063220, PCLS conditions and entitlement | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm063220 | 30 November 2026 |
| S48 | PTM063230, PCLS general limits (permitted maximum) | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm063230 | 30 November 2026 |
| S49 | PTM063240, PCLS applicable amount | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm063240 | 30 November 2026 |
| S50 | PTM063300, uncrystallised funds pension lump sum | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm063300 | 30 November 2026 |
| S51 | PTM062701, drawdown from 6 April 2015: overview | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062701 | 30 November 2026 |
| S52 | PTM062730, flexi-access drawdown fund (no drawdown fund before 6 April 2015) | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062730 | 30 November 2026 |
| S53 | PTM062400, lifetime annuity | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062400 | 30 November 2026 |
| S54 | PTM056510, MPAA: general | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm056510 | 30 November 2026 |
| S55 | PTM056520, MPAA: trigger events | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm056520 | 30 November 2026 |
| S56 | PTM056530, MPAA: payments that do not trigger | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm056530 | 30 November 2026 |
| S57 | PTM044220, relief at source | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm044220 | 30 November 2026 |
| S58 | PTM044210, methods of relief: introduction (net pay) | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm044210 | 30 November 2026 |
| S59 | FA 2004 s.192, relief at source | https://www.legislation.gov.uk/ukpga/2004/12/section/192 | amended to 07/02/2019; no outstanding effects |
| S60 | HMRC, "Low Earner's Pension Payment: tax relief for net pay arrangements" | https://www.gov.uk/government/publications/low-earners-pension-payment-tax-relief-for-net-pay-arrangements | published 23 November 2026 |
| S61 | gov.uk, "Tax on a private pension you inherit" | https://www.gov.uk/tax-on-pension-death-benefits | none shown |
| S62 | PTM073010, tax on lump sum death benefits from 6 April 2016 | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm073010 | 30 November 2026 |
| S63 | PTM073200, uncrystallised funds lump sum death benefit | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm073200 | 30 November 2026 |
| S64 | PTM073600, flexi-access drawdown fund lump sum death benefit | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm073600 | 30 November 2026 |
| S65 | PTM072430, beneficiary's flexi-access drawdown | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm072430 | 30 November 2026 |
| S66 | gov.uk, "Individual Savings Accounts: If you die" and "Overview" | https://www.gov.uk/individual-savings-accounts/if-you-die ; https://www.gov.uk/individual-savings-accounts | none shown |
| S67 | HMRC guidance, "How to manage additional permitted subscriptions" | https://www.gov.uk/guidance/manage-additional-permitted-subscriptions-into-an-isa | 6 April 2024 |
| S68 | gov.uk, "Tax on dividends" and "How dividends are taxed" | https://www.gov.uk/tax-on-dividends ; https://www.gov.uk/tax-on-dividends/how-dividends-are-taxed | none shown |
| S69 | gov.uk, "Tax on savings interest: how much is tax free" | https://www.gov.uk/apply-tax-free-interest-on-savings/how-much-is-tax-free | none shown |
| S70 | HM Treasury/HMRC policy paper, "Pensions relief relating to net pay arrangements" | https://www.gov.uk/government/publications/low-earners-anomaly-pensions-relief-relating-to-net-pay-arrangements/pensions-relief-relating-to-net-pay-arrangements | published 20 July 2022 |

**Not used, and why.** HMRC's developer "tax calculation" guide (developer.service.hmrc.gov.uk) returned no readable text, so its allocation order is not relied on. The UK Parliament bills site is not on the allowed source list, so the status of Finance Bill 2026-27 is taken only from what [S32] says about it (§9 Q2).

---

## 1. The tax year and the April 1–5 approximation (§5.1, §19 q8)

**Rule.** A tax year begins on 6 April and ends on the following 5 April. "The tax year 2026-27" is the year beginning 6 April 2026 [S1 s.4(3)–(4)].

**What the model does.** The pack's `FiscalYear` starts in month 4. Period *k* covers April of year *y* to March of *y*+1 and is labelled "*y*/*yy*+1" (docs/07 §5.1).

**What the approximation changes.** Each is listed on the limitations screen (§10).
1. **Income on 1–5 April** is counted in the tax year that starts that month, though it belongs to the year before. Streams accrue by month, so about 5/30 of April's flow lands in the wrong year. Bands and allowances are not scaled for this.
2. **Law that starts on 6 April** (every rate change, the 2028 minimum pension age) applies from 1 April in the model. For the minimum pension age (§3.1) the six days fall in the same period as the change, so the period result is unaffected apart from flows on 1–5 April 2028.
3. **Birthdays and deaths on a day.** Pension access (55 or 57) starts on the birthday, and the death-benefit test turns on whether the member had reached 75 on the day of death (§6). The model has months. The pack reads the full date of birth (docs/07 §5.1), but must choose how a month that contains the birthday is treated. That choice is open (§9 Q11). The two candidates are:
   - *open in the birthday month*: allows up to 30 days of access the law does not, and treats a death in the 75th-birthday month as after 75 or before 75 depending on the death day, which the model doesn't have;
   - *open from the month after the birthday, unless the birthday is the 1st*: never allows access early, but delays it by up to a month.
4. **Scottish status** is fixed for a whole tax year (§2.2). The model takes the region at the end of a period (docs/07 §7.7), so the timing of a move can differ from the law's test.

**Model at 1.0.** `Jurisdiction::fiscal_year()` returns month 4. `tax_year_label`. Milestones (§3.1) carry the day-level date in their label even though they resolve to a month. Pack state: none.

---

## 2. Income tax structure

### 2.1 The individual is the unit
Each person is taxed on their own income, with their own personal allowance and bands (docs/07 §6.2). Nothing in part 1 joins a couple's income. Marriage Allowance is in part 2.

**Model at 1.0.** `tax` is per person inside one call, with `margins` per person. Pack state: per-person, per-tax-year accumulators (gross relief-at-source contributions, §5.2).

### 2.2 Who is a Scottish or Welsh taxpayer
- A person is a Scottish taxpayer **for a tax year** if they are UK resident and meet one of three tests: a close connection with Scotland, or (with no close connection anywhere in the UK) more days in Scotland than in any other part of the UK, or being a Scottish MP or MSP [S30 s.80D(1)–(4)]; a Welsh parliamentarian is excluded [S30 s.80D(4A)–(4B)]. HMRC explains a close connection through having one's main place of residence in Scotland for at least as much of the year as in any one other part of the UK [S31 STTG2000]. HMRC says a person who meets a test is a Scottish taxpayer "for that tax year" [S31 STTG2000]. The spec reads this as one status for the whole year. No source read says in terms that there is no part-year status, so that reading is listed for confirmation (§9 Q18).
- Welsh rates apply to someone who lives in Wales, using their main home, for longer than anywhere else in the UK in the year [S27].
- Sections 80E and 80F of the Scotland Act 1998 (the detail of close connection and day counting) were not read. The model doesn't need them, because the region is a user input.

**Model at 1.0.** Region from `JurisRef` and `Scenario::moves`. The region in force at the end of the period applies to the whole period (docs/07 §7.7). The law looks at the main residence over the whole year, so a move late in a year gives a different answer from the law. This is already a stated limitation (§15.3). **⚠ Seam (minor):** the region belongs to the household, but status belongs to each person. Two people in one household can in law have different status (rare). Listed in §8.

### 2.3 How the liability is worked out
ITA 2007 s.23 sets seven steps [S10]:
1. Add up the income charged to tax ("total income"); each kind is a "component".
2. Deduct reliefs (s.24) from the components. The result is "net income".
3. Deduct allowances (the personal allowance) from the components that remain.
4. Charge tax at the applicable rates on what remains.
5. Add up the tax.
6. Deduct tax reductions (s.26).
7. Add any amounts due under s.30.

At Steps 2 and 3, reliefs and allowances are set against the components in whichever way gives the **greatest reduction in tax** [S11 s.25(2)], and only so far as there is income to absorb them [S11 s.25(4)]. **From 2027-28** this is subject to a new rule: so far as possible, they must be set against income other than property, savings and dividend income first [S11 s.25(3A); inserted by S19 s.6(6), and in force for 2027-28 onwards by S19 s.6(8), which S11 itself does not show].

**Model at 1.0.** `tax`. At 1.0 no Step 2 relief is modelled except the net pay deduction (§5.3), which is applied to earnings before they reach `tax`. Step 6 has no reductions at 1.0 (the proposed Pension Tax Allowance, §2.10, would be one). Step 7 has nothing at 1.0.

### 2.4 Kinds of income, and how they map to `Character`
| Kind in law | 2026/27 | From 2027/28 | `Character` (docs/07 §6.2) |
|---|---|---|---|
| Non-savings, non-dividend income ("NSND") | main rates (rUK) or Scottish rates | main rates or Scottish rates; property income now separate | `Earnings`, `StatePension`, `DefinedBenefit`, `Annuity`, `PensionTaxable`, `Other` |
| Property income | part of NSND | own class: **property rates** [S19 new ITA s.11CA; S20] | `Rental` |
| Savings income | savings rates, UK bands for everyone | savings rates [S18] | `Interest` |
| Dividend income | dividend rates | dividend rates | `Dividends` |
| Not income | — | — | `PensionTaxFree`, `TaxFree`, `Windfall` |

Property income is defined by reference to ITTOIA 2005 Part 3 (property business profits and some related receipts) [S19 new ITA s.17A]. A rental stream entered net of costs (docs/07 §5.7) is treated as the profit.

### 2.5 The personal allowance and its taper †
- **Amount.** £12,570 [S12 s.35(1)]. Held at £12,570 for every tax year up to and including 2030-31, with indexation switched off for those years [S15 s.5(2)–(3), as extended by S22 s.10(3)–(4)]. Shown for 2026-27 by [S24] and for 2026-27 and 2027-28 by [S33].
- **Taper.** If adjusted net income (ANI) is over £100,000, the allowance is reduced by half the excess [S12 s.35(2)]. If the result is not a whole number of pounds, it is **rounded up** to the next pound [S12 s.35(3)]. It reaches nil at £125,140 of ANI [S25].
- **Adjusted net income** [S14 s.58]: net income (§2.3 Step 2), minus the grossed-up amount of Gift Aid payments (not modelled), minus the **gross** amount of pension contributions that got relief at source (the amount before the deduction of tax at source), plus back certain trade union and police payments (not modelled).
- **Per person, per year.** The allowance belongs to the person and to the tax year.
- **Indexation once the freeze ends.** After 2030-31, s.57 indexes the personal allowance by the September CPI, rounding up to a multiple of £10 [S13 s.57(2)–(3)]. The list of amounts that s.57 indexes, as read, does not include the £100,000 income limit in s.35(2). So the £100,000 appears not to be indexed. This needs confirming (§9 Q16).
- **Marginal rate in the taper.** Between £100,000 and £125,140 of ANI each extra £1 of income removes 50p of allowance, so the marginal rate is the band rate × 1.5. This is not a cliff (docs/07 §6.3).

**Model at 1.0.** `tax`, per person. Needs ANI, so `tax` needs that person's gross relief-at-source contributions for the year (§5.2). `targets()`: "personal allowance" and "taper start" are per-person targets (Appendix C). Pack state: `ras_gross[person][tax_year]`.

### 2.6 Rates and bands: England, Wales and Northern Ireland
All limits are on **taxable income** (after the personal allowance).

| Figure | 2026/27 | 2027/28 | Status and source |
|---|---|---|---|
| Basic rate limit (BRL) | £37,700 | £37,700 | Law, frozen to 2030-31 [S2 s.10(5); S15 s.5(1),(3); S22 s.10(2),(4)] |
| Higher rate limit (HRL) | £125,140 | £125,140 | Law: twice the personal allowance plus the s.35(2) income limit, so 2 × £12,570 + £100,000 [S2 s.10(5A)] ((5B), on the Treasury order, is not needed for these years); figure shown for 2026/27 in [S24] and for both years in [S33] |
| Basic / higher / additional rate (NSND) | 20% / 40% / 45% | 20% / 40% / 45% | 2026/27 law [S16 s.2]. 2027/28 **not yet law**: [S32 measure 1.3] says Finance Bill 2026-27 will impose the 2027-28 charge and set the main rates, without giving percentages; the 20/40/45 figures for 2027/28 come from [S33] only. See §9 Q2 |
| Savings basic / higher / additional | 20% / 40% / 45% | **22% / 42% / 47%** (law) | 2026/27 [S16 s.3(2)]. 2027/28 [S18 s.5]. **Proposed 24% / 44% / 49%** [S32 measure 1.1; S33; S34], §9 Q1. [S34]'s "current law" says FA 2026 s.5 set the 2027-28 rates but gives no percentages, and doesn't say the proposal replaces them |
| Property basic / higher / additional | main rates | **22% / 42% / 47%** (law) | 2027/28 [S20 s.7; S19 s.6(8)]. **Proposed 24% / 44% / 49%** [S32 measure 1.2; S33; S34], §9 Q1. [S34] likewise cites FA 2026 s.7 without percentages |
| Dividend ordinary / upper / additional | 10.75% / 35.75% / 39.35% | 10.75% / 35.75% / 39.35% | Ordinary and upper raised from 8.75% and 33.75% for the tax year 2026-27 and subsequent tax years [S17 s.4(2)]; additional rate shown for 2026/27 in [S24] and for both years in [S33] |
| Starting rate for savings | 0% on up to £5,000 | 0% on up to £5,000 | Limit held at £5,000 for 2026-27 to 2030-31 with indexation off [S4 s.12(3) and its modification note; S9 note C20] |
| Savings allowance (savings nil rate) | £1,000 / £500 / nil | same | [S6 s.12B(2)–(4)]; [S33] shows the £1,000 and £500 for both years; the nil amount is from [S6] only |
| Dividend allowance (dividend nil rate) | £500 | £500 | [S7 s.13A(2)]; [S33] |

**Wales.** For 2026/27 [S27] lists Welsh bands of 0% to £12,570, then 20%, 40% and 45%, with the same boundaries that [S25] gives for the UK; [S27] itself doesn't say they match. Schedule 2 lets the Senedd set Welsh property rates [S21 Sch.2 Part 2] from a tax year the Treasury appoints by regulations, which must be after 2026-27, so 2027/28 at the earliest [S21 s.8(2)–(4)]; the regulations were not found. Wales is treated as rUK in part 1.

**Source discrepancy (immaterial).** [S24] shows the additional rate as "Over £125,141"; [S25] and [S33] show "Over £125,140". The statute sets the limit, and the model is continuous, so the model uses £125,140 [S2].

### 2.7 Rates and bands: Scotland
Scottish rates apply only to a Scottish taxpayer's NSND income [S3 s.11A; S26; S31 STTG1000]. Savings and dividends use the UK rates and bands of §2.6 [S26: "the same tax as the rest of the UK"]. The personal allowance and taper are the UK ones (§2.5) [S28].

**2026/27**, as limits on taxable income [S29, the draft Scottish Rate Resolution; the same figures appear as in force in S24, updated 6 April 2026]:

| Band | Rate | Taxable income |
|---|---|---|
| Starter | 19% | up to £3,967 |
| Scottish basic | 20% | £3,967 – £16,956 |
| Intermediate | 21% | £16,956 – £31,092 |
| Higher | 42% | £31,092 – £62,430 |
| Advanced | 45% | £62,430 – £125,140 |
| Top | 48% | above £125,140 |

[S28] shows the same bands as total income for someone with the standard allowance (starter from £12,571 to £16,537, and so on to top above £125,140).

**2027/28: not published.** The Scottish Rate Resolution for 2027-28 had not been found on 2026-12-02. [S28] says the higher, advanced and top thresholds "are assumed to be maintained" in cash terms until 2028-29. That is a planning assumption by the Scottish Government, not law (§9 Q4).

**Scottish property income from 2027/28: unclear.** Schedule 2 lets the Scottish Parliament set different rates for property income, using the same limits as other income [S21 Sch.2 para 1, new Scotland Act s.80C(2BA)]. Commencement is by Treasury regulations, for a tax year after 2026-27 [S21 s.8(2)–(4)], and those regulations were not found. [S34] and [S32 measure 1.2] say the 2027/28 property rates apply in England, Wales and Northern Ireland, and that Scotland and Wales can set their own. Whether a Scottish taxpayer's property income in 2027/28 is taxed at Scottish rates, at Scottish property rates, or at UK property rates is open (§9 Q3).

**Model at 1.0.** `tax`, selected by the person's region. `regions()` lists `eng`, `wls`, `nir`, `sct`. Figures: Scottish limits are not frozen by statute; they are set each year by resolution. Indexing them past 2026/27 is a scenario assumption, not law.

### 2.8 The order in which income uses the bands
- **Savings and dividends are the top slice.** Savings and dividend income are treated as the highest part of total income, with dividends above savings [S8 s.16(3)–(5)]. This applies for all income tax purposes except life-insurance top-slicing [S8 s.16(2)].
- **Property income from 2027/28** sits immediately below savings income (or immediately below dividends if there are no savings), and is the top slice if there are neither [S19 new ITA s.16A(3)–(4)].
- So the order from the bottom is: **NSND other than property → property (from 2027/28) → savings → dividends.**
- **Allowances are set against the bottom first in practice**, under the greatest-reduction rule (2026/27) and the s.25(3A) priority (2027/28) (§2.3). For 2026/27 the statute requires the most favourable allocation, not a fixed order. The pack must either show that "NSND first" always gives the greatest reduction for the income kinds modelled, or search the allocations (§9 Q12).
- **Starting rate for savings.** Savings income is charged at 0% on as much of it as falls within the first £5,000 of taxable income, where it would otherwise be charged at the basic rate [S4 s.12(1),(3)]. Because savings sit above NSND income, every £1 of other taxable income reduces the £5,000 by £1; with £17,570 or more of other income (with the standard allowance) none is left [S69].
- **Savings allowance.** Above the starting-rate limit, the next £A of savings is charged at the savings nil rate [S5 s.12A(3)–(4)]. £A is £1,000 if none of the person's income is higher-rate income, £500 if some is but none is additional-rate income, and nil if any is additional-rate income [S6 s.12B(2)–(4)]. Income that would have been charged at the higher or additional rate but for a nil rate counts [S6 s.12B(8)].
- **Dividend allowance.** The first £500 of dividend income is charged at the dividend nil rate [S7 s.13A(2)].
- **Nil-rate income still uses up band.** The statute frames the nil rates as rates charged on income that stays in total income, and s.12B(8) classifies a person by the band their nil-rate income would otherwise fall in [S6]. gov.uk tells people to add all interest and all dividends to other income to find their band [S68; S69], and its worked example puts the £500 of allowance dividends inside the basic-rate band [S68]. No source read says this in so many words, so it is listed for confirmation (§9 Q6).

### 2.9 A Scottish taxpayer's savings and dividends
- NSND income uses the Scottish bands (§2.7). Savings and dividend income use the UK savings and dividend rates and the UK limits (BRL £37,700, HRL £125,140) [S26; S3 s.11A, which charges Scottish rates only on non-savings income]. Section 16(1)(za) decides only which part of a Scottish taxpayer's income is savings income [S8].
- Savings and dividends are still the top slice of total income (§2.8). Their position in the UK bands is found by counting the person's taxable NSND income below them.
- For the savings allowance, a Scottish taxpayer is classified by the rate their income would bear **as if they were not a Scottish taxpayer** [S6 s.12B(8)(a)(iv), (b)(iv)]. So a Scottish taxpayer paying 42% on NSND income between £31,092 and £37,700 of taxable income is still a basic-rate taxpayer for the savings allowance.
- No HMRC worked example of a Scottish taxpayer with savings or dividends was found. The reading above combines s.11A, s.12B(8) and s.16, and should be confirmed (§9 Q5, Q6).

### 2.10 Proposed, not law: the Pension Tax Allowance
Budget 2026 proposes, for 2027-28 to 2029-30, a tax reduction for people who are above State Pension age, or reach it within the tax year, and whose total income is at most the full new State Pension (£13,036.40 in 2027-28). The reduction equals 20% of the gap between the full new State Pension and the personal allowance (up to £94 in 2027-28), withdrawn at £1 for every £3 of income above that level, and gone at £13,319. It applies to Scottish taxpayers at 20%, gives no refund, and is delivered without a claim [S35; S32 measure 1.4; S33]. It is to be legislated in Finance Bill 2026-27 [S32]. **Not a scheduled change**; listed as §9 Q13. If enacted it is a Step 6 tax reduction in `tax`, and needs to know whether the person is above State Pension age or reaches it within the year, which is a part 2 rule.

### 2.11 Computing a person's tax: the order of operations for a Verifier
For one person, one tax year *y*, after the period's streams, contributions and withdrawals have been settled:

1. **Components.** NSND = earnings (already net of net-pay pension contributions, §5.3) + State Pension + DB pension + annuity + taxable pension withdrawals + other taxable income; plus rental, which is NSND in 2026/27 and property income from 2027/28. Savings = interest. Dividends = dividends. Tax-free amounts are left out.
2. **Net income** = sum of components.
3. **ANI** = net income − *g*, where *g* is the gross relief-at-source contributions paid in *y* (§5.2).
4. **Personal allowance** PA = £12,570 if ANI ≤ £100,000; otherwise max(0, £12,570 − (ANI − £100,000)/2), rounded up to a whole £.
5. **Deduct PA** from the components. 2026/27: in the way that gives the least tax (§2.3, §9 Q12). 2027/28: from NSND other than property first, then from property, savings and dividends in the way that gives the least tax.
6. **Extend the limits** for relief at source (§5.2): rUK, BRL and HRL each + *g*; Scottish taxpayer, the Scottish basic limit and every Scottish limit above it each + *g* (and see §9 Q5 on the UK limits for their savings).
7. **Stack** the taxable components from the bottom: NSND (other than property), then property (2027/28), then savings, then dividends.
8. **NSND tax** at the rUK or Scottish rates by band.
9. **Property tax** (2027/28) at the property rates by its position against the rUK limits (Scottish taxpayers: §9 Q3).
10. **Savings tax.** Starting rate 0% on the part of savings below £5,000 of taxable income; then the savings nil rate on the next £1,000, £500 or nil (§2.8); then the savings basic, higher and additional rates by position against BRL and HRL (as extended).
11. **Dividend tax.** 0% on the first £500; the rest at 10.75%, 35.75% and 39.35% by position against BRL and HRL. The £500 occupies band (§2.8).
12. **Total** = sum of 8–11. No Step 6 or Step 7 amounts at 1.0.

Then **margins**: `marginal_rate` is the finite difference of this total for a small rise in that person's `PensionTaxable` income (which is NSND, so it lands at the top of NSND and pushes savings and dividends up), and `next_threshold` is how far income can rise before that rate changes (docs/07 §6.2). In the taper the rate includes the 1.5 factor (§2.5).

### 2.12 Frozen figures, when they unfreeze, and scheduled changes (§6.4, §19 q16)
| Figure | Frozen until (inclusive) | Afterwards, by law | Source |
|---|---|---|---|
| Personal allowance £12,570 | 2030-31 | Indexed by September CPI, rounded up to £10 (s.57), unless Parliament decides otherwise | [S15; S22; S13] |
| Basic rate limit £37,700 | 2030-31 | Indexed by September CPI, rounded up to £100 (s.21) | [S15; S22; S9 s.21(3)] |
| Higher rate limit £125,140 | follows the PA and the £100,000 | 2 × PA + £100,000 | [S2 s.10(5A)] |
| £100,000 income limit | no indexation provision found | — | [S12; S13], §9 Q16 |
| Starting rate limit for savings £5,000 | 2030-31 | Indexed by September CPI, rounded up to £10 (s.21) | [S4; S9 note C20; S9 s.21(3A)] |
| Savings allowance £1,000/£500 | fixed in statute; Treasury may change by regulations | — | [S6 s.12B(5)] |
| Dividend allowance £500 | fixed in statute | — | [S7] |
| Scottish limits | set annually by resolution; no statutory freeze | — | [S28; S29] |

The "afterwards, by law" column is what the statute says will happen; whether a scenario assumes that, or a further freeze, is the scenario's "what happens when a freeze ends" decision (docs/07 §5.6).

**Scheduled changes (law on 2026-12-02)**
| From | Figure | Value | Source |
|---|---|---|---|
| 2026/27 | dividend ordinary / upper rate | 10.75% / 35.75% | [S17 s.4] |
| 2027/28 | savings basic / higher / additional rate | 22% / 42% / 47% | [S18 s.5] |
| 2027/28 | property income becomes its own class; property rates | 22% / 42% / 47% | [S19 s.6(8); S20 s.7] |
| 2027/28 | allowances set against non-property NSND first | rule | [S11 s.25(3A); S19 s.6(6),(8)] |
| 2028/29 | normal minimum pension age | 57 | [S36 s.279(1)(a)(iii)] (§3.1) |
| 2027/28 | inheritance tax on unused pension funds (deaths from 6 April 2027) | not modelled | [S23 s.71] (§6.3) |

The savings and property rates for 2027/28 are tagged with the open question §9 Q1, because Budget 2026 proposes different figures for the same year.

---

## 3. Pension access

### 3.1 Normal minimum pension age †
- **Rule.** A registered scheme may not normally pay a member's pension or lump sum before normal minimum pension age (NMPA) [S37]. NMPA is **55** on and after 6 April 2010 and before 6 April 2028, and **57** on and after 6 April 2028 [S36 s.279(1)(a)(ii)–(iii)], [S37].
- **What it is measured against.** The member's age on the date of payment: access starts on the birthday.
- **The 2028 rise is a date, not a cohort.** The statute switches the age on 6 April 2028 for everyone. A person who turned 55 before that date but is under 57 on it loses the right to take benefits until 57, unless they have a protected pension age. Sources read do not say what happens to a drawdown or annuity already in payment for such a person (§9 Q7).
- **Exceptions, not modelled at 1.0:** uniformed services schemes stay at 55 [S36 s.279(1)(b)]; ill-health early retirement [S37]; a protected pension age, which is scheme by scheme, and below 57 applies only where the member had an unqualified right under rules in place on 11 February 2021 and held it before 4 November 2021 [S38]; older protected pension ages from before 2006 [S37]. Scheme rules may also set a higher age [S37].

**Model at 1.0.** `access(ctx, acct)` returns `Closed` for a DC or SIPP account until the owner reaches NMPA for the date of the period, and `Open` afterwards. It can therefore move from `Open` back to `Closed` for someone aged 55–56 on 6 April 2028 (Appendix E case 8). `milestones()` emits `uk.min_pension_age` per person, the first date on which they meet the NMPA in force on that date:
- 55th birthday before 6 April 2028 and 57th birthday on or before 6 April 2028: the 55th birthday;
- 55th birthday before 6 April 2028 but aged 55 or 56 on that date: the 55th birthday, then a note that access closes on 6 April 2028, and a second milestone on the 57th birthday;
- 55th birthday on or after 6 April 2028: the 57th birthday.

The pack test in docs/07 §6.1 (milestone date = first period in which `access` changes) must allow for the middle case, where `access` changes three times. The label says it depends on the scheduled change. Figures: a `ScheduledChange { from_tax_year: 2028, figure: nmpa, value: 57 }` with [S36]; not indexed. Pack state: none.

### 3.2 Crystallised and uncrystallised funds
- A DC pot is **uncrystallised** until funds are designated to drawdown, used to buy an annuity, or paid out as an uncrystallised funds lump sum. A member designates a chosen amount into a **flexi-access drawdown fund**; the rest of the pot can stay uncrystallised [S51; S52].
- A tax-free lump sum with drawdown (a PCLS, §3.4) can be taken only when funds first come out of uncrystallised rights; it cannot be taken again from a fund already designated, and no new PCLS arises when an existing drawdown fund buys an annuity [S47, on drawdown entitlement and on existing drawdown funds; S53].
- So one account holds two sub-balances with different rules: uncrystallised *U* and crystallised (drawdown) *C*.

**Model at 1.0.** `UkAccountFacts { crystallised }` (docs/07 §5.6). **⚠ Seam:** the core grows and charges the account balance as one number (docs/07 §7.1 step 10), and no hook tells the pack about growth or fees on a pension account. A crystallised *amount* in pack state therefore drifts away from the real split as soon as the balance grows. The pack can keep the crystallised **share** of the balance instead (growth and fees then fall on both parts in proportion, which matches how the two parts are invested in the same pot), updating the share in the effects of `characterise` and `annuity_purchase`. The data model in §5.6 names an amount, so this needs deciding at the seam (§8 S4).

### 3.3 The lump sum allowance and the lump sum and death benefit allowance †
- **Amounts.** Lump sum allowance (LSA) **£268,275** [S44 s.637P; S39]. Lump sum and death benefit allowance (LSDBA) **£1,073,100** [S46 s.637R; S40]. Both are fixed sums with no indexation provision in the sections read [S44; S46]; [S33] shows the same figures for 2026/27 and 2027/28. They are not set per tax year: they are lifetime allowances of the individual.
- **Per person across all schemes.** The allowance belongs to the individual [S39]. Each later event uses what is left after earlier events [S45 s.637Q(3)–(5)].
- **What uses the LSA.** Only the **tax-free part** of a pension commencement lump sum (PCLS) or an uncrystallised funds pension lump sum (UFPLS) ("relevant lump sums"), [S45 s.637Q(2), (5)–(6): the previously used amount is the sum of the non-taxable amounts], and stand-alone lump sums [S41; S39]. HMRC's example debits only the 25% tax-free element of a UFPLS [S42, example "Lilian"].
- **What uses the LSDBA.** The same tax-free amounts, plus serious ill-health lump sums and lump sum death benefits [S41; S40]. Excluded: charity lump sum death benefits, trivial commutation lump sum death benefits, and payments from rights that crystallised under FA 2004 s.216 [S40; S41; S62].
- **Excess.** A lump sum above what is left is taxed at the person's marginal rate [S39; S40]. A PCLS can be paid only if the member has some LSA and some LSDBA left [S39; S40].
- **Before 6 April 2024.** For someone who took benefits before 6 April 2024, the standard transitional rule reduces the LSA by 25% of the lifetime allowance they had used, and the LSDBA by 25% of it (100% in two cases about ill-health and death lump sums), to no less than nil [S42; S43]. A person with evidence may instead get a certificate showing the tax-free lump sums actually taken, which are deducted instead [S42]. HMRC example: £100,000 of lifetime allowance used leaves £268,275 − £25,000 = £243,275 of LSA [S42, "George"].
- **Protections** (primary, enhanced, fixed, individual) can give higher allowances [S39]. Not modelled at 1.0 (docs/07 §15.3).

**Model at 1.0.** Read by `characterise` (UFPLS, PCLS) and `annuity_purchase` (tax-free share), and by `on_death` (LSDBA). Pack state per person: `lsa_used` and `lsdba_used` (lifetime), seeded from `UkPersonFacts::lump_sum_allowance_used` (docs/07 §5.6). The person form should let the user enter either the LSA already used or, for pre-2024 benefits, the lifetime allowance percentage used, which the pack converts by [S42]/[S43]. Not reset per tax year. `targets()`: "tax-free amount only" is the remaining tax-free entitlement.

**⚠ Seam (the most important finding):** the allowance is per person, but `characterise(ctx, acct, gross)` is called once per account, with pack state lent read-only, and its effects applied only after settle (docs/07 §6.1). When one person draws from **two** pots in the **same** period (Appendix E case 1, as soon as the drawdown order takes from both), the second call cannot see the allowance the first call used. Both calls would grant tax-free cash from the same remaining allowance, and together could exceed it. See §8 S1.

### 3.4 Tax-free cash with drawdown (PCLS) †
- **Limit.** The PCLS may not exceed the **permitted maximum**, which is the lowest of: the **applicable amount**; the available LSA; the available LSDBA [S48]. An enhanced LSDBA is ignored for this purpose [S48].
- **Applicable amount for drawdown:** one-third of the amount designated to drawdown, less any part attributable to a disqualifying pension credit (a pension-sharing credit from a pension already in payment) [S49, Sch.29 para 2A; S48]. Pension credits are not modelled, so the model uses one-third. Equivalently 25% of designated amount plus lump sum. HMRC example: £400,000 pot, £300,000 designated, PCLS £100,000 [S49 example 1].
- **For a lifetime annuity:** one-third of the annuity purchase price, excluding any part of it that came from an existing drawdown fund [S49, para 2B; S53].
- **Timing.** The PCLS is paid in connection with becoming entitled to the pension, within six months before to twelve months after [S47]. Not modelled: the model takes it in the same period as the designation.
- **Tax.** The PCLS up to the permitted maximum is tax-free [S48]; above it is not a PCLS and is treated as an unauthorised payment unless a regulation authorises it [S48]. The model never pays more than the permitted maximum as a PCLS.
- **MPAA.** Taking a PCLS does not trigger the MPAA [S56].

**Model at 1.0.** `characterise` for a DC account under a "drawdown" access method (scenario decision in `PackData`): for a withdrawal that the drawdown policy asks to be tax-free first, take *T* = min(the tax-free amount wanted, *U*/4, available LSA, available LSDBA) as `PensionTaxFree`, designate 3*T* of *U* into *C*, so that *U* falls by 4*T* in all (designation of exactly 3*T* gives an applicable amount of *T*), and record *T* against both allowances. If the LSA or LSDBA is the binding limit, the member may designate more than 3*T*, and the pack designates only 3*T* unless the scenario says otherwise. Because the solver asks for an amount, the pack must decide how much to designate per withdrawal; the simplest rule is to designate exactly 3*T* when the tax-free part is wanted. Effects: `lsa_used += T`, `lsdba_used += T`, account `crystallised` updated. **⚠ Seam:** a user who wants "take all the tax-free cash at 60 and leave the rest in drawdown" is describing a dated, one-time crystallisation that is not driven by the period's spending. No event effect or hook does this (§8 S2).

### 3.5 Uncrystallised funds pension lump sum (UFPLS) vs flexi-access drawdown †
**UFPLS** [S50]:
- Paid from **uncrystallised** funds in a money purchase arrangement, at or after NMPA (or under the exceptions in §3.1). Any number of UFPLS may be paid, each from part of the pot.
- **25% is tax-free and 75% is taxed as pension income**, unless the 25% exceeds the **permitted maximum**, which for a UFPLS is the lower of the available LSA and the available LSDBA. Any part of the 25% above it is taxed as pension income at the member's marginal rate.
- Not available to a member with primary or enhanced protection and lump sum rights over £375,000 at 5 April 2006 [S50] (protections not modelled).
- **Triggers the MPAA**, immediately before the first UFPLS is paid [S55 item 4].
- Formula, for a UFPLS of *X*: tax-free *T* = min(0.25*X*, available LSA, available LSDBA); taxable = *X* − *T*; `lsa_used += T`; `lsdba_used += T` [S50; S45; S42 "Lilian"].
- PAYE is applied by the payer [S50]. Emergency coding and later repayment are cash-flow timing within the year and are not modelled.

**Flexi-access drawdown** [S51; S52]:
- Designation of uncrystallised funds into a flexi-access drawdown fund, optionally with a PCLS (§3.4). There is no minimum or maximum withdrawal [S51].
- **Every withdrawal is taxable pension income** of the member at their marginal rate [S51; S52].
- **Triggers the MPAA** immediately before the first income withdrawal (or short-term annuity payment) from the fund, not on designation or on the PCLS [S55 item 1; S52; S56].

**The difference the model shows.** With UFPLS each pound withdrawn is ¼ tax-free and ¾ taxable, and the allowance is used gradually. With drawdown the tax-free cash comes first (up to a third of what is designated), and later withdrawals are fully taxable.

**Model at 1.0.** `access`: `Open` from NMPA. `characterise(ctx, acct, gross)`: the account's access method decides the split (UFPLS or drawdown, a `PackData` decision on the scenario or the account). Returns `IncomeParts` with `PensionTaxFree` and `PensionTaxable` and effects: allowance use, `crystallised` share, and `mpaa_triggered = Some(month)` if not already set. The fixed-point solver calls `characterise` repeatedly; only settled effects apply (R3), which suits this. `targets()`: "tax-free amount only" (drawdown: the remaining PCLS; UFPLS: no withdrawal is only tax-free, so this target is not offered for a UFPLS account, §8 S7). Pack state: per account (`crystallised` share, access method), per person (`lsa_used`, `lsdba_used`, `mpaa_triggered`).

### 3.6 Annuity purchase from a DC pot (§7.11) †
- **What can buy one.** A lifetime annuity can only be bought from a money purchase arrangement: with uncrystallised funds, a drawdown fund or a flexi-access drawdown fund [S53].
- **Tax-free share.** When bought from uncrystallised funds, a PCLS of up to one-third of the annuity purchase price can be paid, within the permitted maximum (§3.4) [S53; S49 para 2B]. None arises from funds already in drawdown [S53; S47]. So for an amount *A* taken from *U* with `tax_free_first`: *T* = min(*A*/4, available LSA, available LSDBA); premium = *A* − *T*. (The one-third of the premium and one-quarter of *A* agree when uncapped: *T* = (*A* − *T*)/3.) From *C*: *T* = 0, premium = *A*.
- **Income.** Taxed as pension income under PAYE [S53].
- **Guarantee.** Since 6 April 2015 a guarantee period can be of any length [S53].
- **MPAA: does buying an annuity trigger it?** A lifetime annuity that **cannot decrease** except in prescribed circumstances does **not** trigger the MPAA [S56 item 5]. One whose contract lets the income decrease does trigger it, immediately before the first annuity payment [S55 item 6]. Since 2015 a lifetime annuity may decrease in any circumstances its contract sets out [S53]. So a level or fixed-escalation annuity does not trigger; whether an **inflation-linked** annuity (whose payments could in principle fall with prices) is one that "can decrease" depends on the prescribed circumstances in SI 2006/568, which was not read (§9 Q10). Appendix C's expectation is confirmed for a standard (level) lifetime annuity.

**Model at 1.0.** `annuity_purchase(ctx, from, amount, tax_free_first) -> AnnuityFunding { premium, tax_free_cash, income_character: Annuity, effects }`, with effects `lsa_used`, `lsdba_used`, `crystallised` share, and `mpaa_triggered` only if the chosen escalation can decrease (§9 Q10). `annuity_sources()`: `uk.dc_workplace`, `uk.sipp`. The annuity stream is taxed through `characterise` as NSND (`Character::Annuity`). Pack state: as §3.5. Purchase from both *U* and *C* in one event splits *A* by the account's crystallised share.

### 3.7 The money purchase annual allowance (MPAA) and what triggers it †
- **Amount.** £10,000 from 2023-24 [S54]; £10,000 for 2026/27 and 2027/28 [S33]. No unused MPAA can be carried forward [S54].
- **Triggers** (the earliest is when the person "first flexibly accesses") [S55]: the first payment from a newly designated flexi-access drawdown fund; the first UFPLS; the first payment of a lifetime annuity that can decrease; and others not modelled (pre-2015 drawdown conversions, stand-alone lump sums with primary protection, scheme pensions from schemes with fewer than 12 pensioners, overseas schemes).
- **Not triggers** [S56]: a PCLS; a trivial commutation or small-pot lump sum; a lifetime annuity that cannot decrease; a scheme pension from a scheme with at least 11 other pensioners; capped drawdown within the cap; payments from a **beneficiary's** flexi-access drawdown fund.
- **How it applies.** It applies from the tax year of the first flexible access and in **every later year** [S54]. In the trigger year only money purchase inputs **after** the trigger count against it [S54]. The charge is worked out two ways (the "alternative" with the MPAA, and the "default" with the full annual allowance) and the higher chargeable amount applies [S54]. The detail of the annual allowance and its charge is in part 2.
- **The trigger is per person, across all schemes** (it is a status of the individual) [S54; S55].

**Model at 1.0.** Set by effects from `characterise` (§3.5) and `annuity_purchase` (§3.6): `mpaa_triggered: Option<YearMonth>` in person state, seeded from `UkPersonFacts::mpaa_triggered` (docs/07 §5.6). Read by `contribute`, which compares the year's money purchase contributions (employee + employer, gross) with £10,000 and raises a warning above it (Appendix E case 2; part 2 adds the full annual-allowance test). **⚠ Seam:** in the pipeline `contribute` (step 2) runs before settle (step 9), so in the trigger period the contributions are checked before the trigger is known. And contributions are a yearly amount with no month, so the pack can't count only the part after the trigger month. The pack can raise the warning only from the next period, or approximate the trigger year by apportioning the contributions by months. §8 S3.

---

## 4. Taxable withdrawals and the bands
- Taxable pension withdrawals (drawdown income, the taxable part of UFPLS, annuity income, any excess over the allowances) are NSND income of the member (`PensionTaxable` or `Annuity`) and sit at the top of NSND, below savings and dividends (§2.8). For a Scottish taxpayer they use the Scottish bands (§2.7) [S3; S26: Scottish rates apply to "wages, pension and most other taxable income"].
- Tax-free parts (`PensionTaxFree`) are not income.

**Model at 1.0.** `characterise` returns the parts; `tax` taxes them. `targets()` (Appendix C): personal allowance; top of the basic-rate band (rUK: PA + BRL; Scottish: which "basic" band the user means is ambiguous, because the Scottish basic band ends at £16,956 while the UK basic rate limit, which governs savings, is £37,700 — the pack should offer both by name); top of the higher-rate band; taper start (ANI £100,000); tax-free amount only (§3.5). Each target is per person (docs/07 §7.4). Appendix E case 7 (a couple filling bands) is expressible: one person's PA filled from their own pension while the other's earnings use theirs.

---

## 5. Contributions: relief at source and net pay

### 5.1 Which method applies
The method is fixed by the scheme, not chosen by the member [S58]. Net pay is described for contributions to an employer's occupational scheme [S58]. Relief at source (RAS) is described for contributions paid net of the relevant rate [S57; S58]. No source read says which kinds of scheme use which method, so the spec makes no claim about it: the method is a per-account fact the user enters (`ReliefMethod`, docs/07 §5.6).

### 5.2 Relief at source, and extending the bands
- **At source.** The member pays the contribution net of "the relevant rate", and the scheme claims that tax from HMRC and adds it to the pot [S57; S59 s.192(1)–(3)]. The relevant rate is the Scottish basic rate for a Scottish taxpayer, the Welsh basic rate for a Welsh taxpayer, and the basic rate otherwise [S59 s.192(1A); S57]. All are 20% for 2026/27 (§2.6, §2.7). So a gross contribution *g* costs the member 0.8*g*; HMRC example £100 gross, £80 paid [S57].
- **Starter-rate Scottish taxpayers and non-taxpayers** still get relief at the Scottish basic rate; HMRC does not recover the difference between the starter and basic rates [S57].
- **Low earners.** A member may get relief on contributions up to the higher of their relevant UK earnings and the basic amount of £3,600; where earnings are below £3,600, relief at source is the only way to get relief on the excess up to £3,600 [S57; S58]. Whether the £3,600 is gross is not stated in what was read (part 2 settles contribution limits).
- **Higher and additional rate relief: extending the limits.** If, apart from this rule, any of the person's income would be charged at the higher or additional rate, then, on a claim, the basic rate limit and the higher rate limit for the year are each increased by the contribution [S59 s.192(4)]. For a Scottish taxpayer with income at a Scottish rate above the Scottish basic rate, the Scottish basic rate limit and every Scottish rate limit above it are each increased instead [S59 s.192(4A)]. For a Welsh taxpayer the rUK limits are increased [S59 s.192(4B)]. The statute's words are that the limits "are increased by the amount of the contribution" [S59 s.192(4), (4A), (4B)].¹ The contribution here is the **gross** amount: s.192(2) treats the member as having paid the tax deducted [S59], and HMRC's examples give the extra relief as the rate difference on the gross [S57, £1,000 example]. The model assumes the claim is made.
- **Effect.** A Scottish intermediate-rate taxpayer gets the extra 1% through the extension of the Scottish basic limit [S59 s.192(4A); S57 on claiming via Self Assessment].
- **Adjusted net income** is reduced by *g* (§2.5) [S14 s.58 Step 3].

¹ Contains public sector information licensed under the Open Government Licence v3.0. Source: Finance Act 2004 s.192, legislation.gov.uk.

**Model at 1.0.** `contribute` returns a `ContributionResult` crediting *g* to the pot, costing the member 0.8*g*, and an effect `ras_gross[person][year] += g`. `tax` reads it from pack state to extend the limits and reduce ANI (Appendix E case 4). **Dependency at the seam:** this works only if the effects of `contribute` are applied before `tax` is called in the same period. docs/07 §6.1 says effects are applied "in pipeline order", which puts step 2 before step 9, but the seam PR should state it. Pack state also needs per-tax-year accumulators with no "start of year" hook to reset them; keying them by tax year from `PeriodCtx` avoids that (§8 S5). For Scottish taxpayers whether the UK limits (which govern their savings and dividends) are extended too is open (§9 Q5).

### 5.3 Net pay
- The employer deducts the contribution from gross pay **before** income tax is worked out, so the member gets relief at their marginal rate with no claim [S58].
- Relief under net pay is at the member's marginal rate [S58], which is 0% for someone whose taxable income is below the personal allowance; a 2022 policy paper says such savers get no relief, while relief at source still adds 20% for non-taxpayers [S70]. HMRC's Low Earner's Pension Payment, from 2024-25, pays people in net pay schemes who did not benefit from relief [S60]. The 2022 paper describes the top-up as equal to the relief not already received at the relevant (basic) rate [S70]; the current page gives no amount [S60]. It is **not modelled** at 1.0 (§9 Q17, §10).
- Net pay contributions do not change ANI separately: they already reduce net income.

**Model at 1.0.** `contribute`: credit the gross contribution to the pot at no relief top-up, and an effect `net_pay[person][year] += c` that `tax` subtracts from `Earnings` before Step 1. (Or the core reduces the earnings stream; either works, but it must be one, §8 S5.) `KindSpec` field `relief: ReliefMethod` on the account (docs/07 §5.6).

---

## 6. On death: pensions and ISAs, before and after 75 †

### 6.1 The age test
The treatment of DC death benefits turns on whether the member (or, for a successor, the beneficiary) had reached **75** at death [S61; S63; S64; S65].

### 6.2 DC pensions
| | Member died **under 75** | Member died **75 or over** |
|---|---|---|
| Lump sum from uncrystallised funds | Tax-free up to the deceased's available **LSDBA**; excess taxed at the recipient's marginal rate [S63; S62] | Taxable on the recipient [S63; S61] |
| Lump sum from a flexi-access drawdown fund | Tax-free; tested against the LSDBA, except a payment from rights that crystallised under FA 2004 s.216 [S64; S62] (read here as rights crystallised under the benefit crystallisation rules before 6 April 2024; the pages don't say so in those words) | Taxable on the recipient [S64; S61] |
| Beneficiary's drawdown or annuity (DC) | Tax-free [S61; S65] | Taxable as the beneficiary's pension income [S61; S65], with tax deducted by the provider [S61] under PAYE [S65] |
| Scheme pension, including a DB dependant's pension | Taxable at any age [S61] | Taxable [S61] |
| Payments from a beneficiary's drawdown fund | do not trigger the MPAA [S56] | do not trigger the MPAA [S56] |

- The LSDBA tested is the **deceased's**, not the recipient's [S62].
- A taxable lump sum paid to a non-individual (a company, trustee, personal representative and so on) bears the special lump sum death benefits charge of 45% instead [S62]. Not modelled.
- **The two-year rule.** Until now, the tax-free treatment of a death under 75 also required the lump sum to be paid, or the funds designated, within two years of the scheme first knowing (or reasonably being expected to know) of the death [S63; S65]. HMRC's manual (updated 30 November 2026) now says there is no two-year period for payments on or after **28 October 2026** [S63; S64; S65], while for beneficiary's drawdown it says the two-year rule still applies to designations made before that date [S65], and [S32 measure 1.18] describes this as a Budget 2026 measure to be legislated in Finance Bill 2026-27. gov.uk's citizen page still describes the two-year rule [S61]. The model has no payment delay, so the rule does not change the model's result either way; the conflict is recorded as §9 Q8.
- **Proposed:** Budget 2026 also proposes a new process for taxing lump sum death benefits above the LSDBA, charged on the beneficiary at their marginal rate for the year of payment rather than as their pension income, retrospective to 6 April 2024 [S32 measure 1.17]. Not law (§9 Q9).
- **Inheritance tax on unused pensions.** For deaths on or after 6 April 2027, Finance Act 2026 brings unused pension funds into the estate for inheritance tax, with connected income tax changes [S23 ss.66–71; s.71 for the date]. **Not modelled at 1.0** (Appendix C), and named on the limitations list (§10).

### 6.3 ISAs
- **Continuing account.** On death an ISA stays tax-free (no income tax or CGT) until the executor closes it, the estate is administered, or 3 years and 1 day after death, when the provider closes it [S66].
- **Additional permitted subscription (APS)** for a surviving spouse or civil partner who was **living with** the deceased at death (not separated by court order, deed, or a relationship that has broken down) [S67]:
  - the limit is the **higher** of the value of the deceased's ISAs at death or when they stopped being a continuing account (all values at one date, not a mix) [S67];
  - it is **on top of** the survivor's own annual subscription limit (£20,000 in 2026/27 [S66]) [S67];
  - it may be paid in a series of subscriptions up to the limit, into a cash, stocks and shares or innovative finance ISA, or a Lifetime ISA within that product's own limits [S67];
  - **time limits:** cash within 3 years of the death, or within 180 days of the end of the estate's administration if later; non-cash assets within 180 days of their passing to the survivor [S67];
  - where the deceased had ISAs with several managers, there is a separate limit with each, and an unused balance cannot move to another manager [S67].
- The ISA is part of the estate for inheritance tax [S66] (not modelled).

### 6.4 Model at 1.0
`on_death(ctx, who) -> SurvivorChanges`. Needs: the deceased's age at death (from the date of birth and the death month, §1 point 3), their remaining LSDBA, and each pension account's crystallised share.
- **ISAs (Appendix E case 6):** pass the deceased's ISA balances into the survivor's ISA as an APS, which does not use the survivor's annual limit. The model ignores the continuing-account phase and the time limits (the survivor is assumed to use the APS at once). Pack state: none beyond the transfer; the survivor's own `contribute` limit is unaffected.
- **Pensions: ⚠ conflict in docs/07.** Appendix E case 6 says `on_death` "passes on the pension". But §5.9 and §15.3 say inherited pensions "are not modelled", and §19 q17 confirms that. Expressing the rule above would need `SurvivorChanges` to create a **new account** of a new kind (a beneficiary's drawdown fund) with its own pack data: whether withdrawals are tax-free (death under 75) or taxable (75 or over), and that it never triggers the MPAA. Whether "inherited wrappers" in `SurvivorChanges` can do that is not stated in §6.1. This is for the lead (§8 S6, §9 Q15).
- The survivor's tax "changes from the next period" (Appendix E case 6) fits: the deceased's own allowance and bands are theirs for the whole tax year of death; part 1 found no rule that moves them to the survivor.

---

## 7. How part 1 maps onto Appendix E

| Case | Expressible? | Note |
|---|---|---|
| 1. Partly crystallised pot at the allowance cap | Yes for one withdrawal; **no** if both pots are drawn in one period | §3.3, §8 S1 |
| 2. MPAA, then a contribution next year | Yes | The trigger year itself is the problem, §3.7, §8 S3 |
| 3. Scottish taxpayer with savings and dividends | Yes, within `tax` | Reading to confirm, §2.9, §9 Q5, Q6 |
| 4. Relief at source, higher-rate taxpayer | Yes, if `contribute`'s effects reach `tax` in the same period | §5.2, §8 S5 |
| 5. DB with commutation and bridging | Part 2 (DB). The lump sum uses the LSA and LSDBA as in §3.3 | |
| 6. Death before 75 with a surviving partner | ISA yes; pension conflicts with §5.9/§15.3 | §6.4, §8 S6 |
| 7. A couple filling bands | Yes | §4 |
| 8. A scheduled change inside the plan | Yes | §3.1. Note the access can close again in April 2028 |
| 17, 18. Property sales | Part 2 (CGT) | |

---

## 8. Where the §6 traits seem unable to express a rule

- **S1. Per-person allowances across several accounts in one period.** `characterise` is per account, and state is read-only until settle. Two withdrawals by one person in one period from two pots each see the full remaining LSA and LSDBA, so the tax-free cash can exceed the allowance (§3.3). The MPAA trigger (§3.7) and, in part 2, any per-person annual limit on withdrawals have the same shape. Options for the seam: thread a period-local scratch state through the `characterise` calls of one settle, in a fixed order; or let `characterise` take all of one person's withdrawals for the period at once.
- **S2. No way to take tax-free cash as a dated decision.** "Take my 25% at 60 and put it in cash" (and Appendix E case 14, "a pension lump sum lands in cash") needs money to move out of a `PreTaxPension` account into a `Cash` account on a date, regardless of spending. Event effects only bring money **in** to `Cash`/`Taxable` accounts or send it **out** to spending; `conversions()` is empty for the UK; `annuity_purchase` is the only dated crystallisation. A designation to drawdown without taking income (to avoid the MPAA) can't be expressed either.
- **S3. The MPAA in its trigger year.** `contribute` runs before settle, and contributions carry no month, so the pack can't test only the inputs after the trigger (§3.7).
- **S4. Crystallised and uncrystallised parts of one balance.** The core grows one balance and tells the pack nothing; a crystallised **amount** in `UkAccountFacts` drifts. A **share** works if the seam agrees (§3.2).
- **S5. Contribution effects reaching `tax`.** `tax` takes only `IncomeBreakdown`. Relief at source (band extension, ANI) and net pay (reduced earnings) must reach it through pack state, so `contribute`'s effects must be applied before `tax` in the same period, and state needs per-tax-year keys (no year-start hook). Probably fine; the seam PR should say so (§5.2, §5.3).
- **S6. Inherited pensions.** Appendix E case 6 and §5.9/§15.3 disagree. If pensions pass on death, `SurvivorChanges` must be able to create an account of a beneficiary kind with its own pack data (§6.4).
- **S7. Targets that depend on the access method.** "Tax-free amount only" means something for a drawdown account and nothing for a UFPLS account. `targets()` returns a fixed list for the pack, not per account (§3.5, §4).
- **S8. Region per household, status per person.** Scottish status is per individual for a whole year (§2.2). Rare in practice; a limitation rather than a change.

---

## 9. Open legal questions for the lead

- **Q1. 2027/28 savings and property rates.** Law: 22% / 42% / 47% [S18; S20]. Budget 2026 proposes 24% / 44% / 49% in Finance Bill 2026-27 [S32; S33; S34]. Which goes in as the `ScheduledChange` until that Bill is enacted?
- **Q2. Is 2027/28 a known year?** Finance Act 2026 imposes the charge and main rates only for 2026-27 [S16 ss.1–3]. The 2027-28 charge and main rates are for Finance Bill 2026-27 [S32 measure 1.3]. The personal allowance and limits for 2027/28 are already law (§2.12). Ship 2027/28 as a built-in year from [S33], or only as scheduled changes?
- **Q3. Scottish taxpayers' property income from 2027/28** (§2.7): Scottish rates, Scottish property rates, or UK property rates? Depends on Treasury commencement regulations under FA 2026 s.8, not found.
- **Q4. Scottish 2027/28 bands and rates** are not published. Index from 2026/27, or hold the higher, advanced and top limits flat as [S28] assumes?
- **Q5. Relief at source for a Scottish taxpayer.** Does s.192(4) also extend the **UK** basic and higher rate limits that govern their savings and dividends, in addition to s.192(4A)? The text of (4) is not limited to non-Scottish taxpayers [S59].
- **Q6. Nil-rate income and the bands.** Confirm that income at the starting rate for savings, the savings nil rate and the dividend nil rate uses up the basic-rate band (§2.8, inferred from [S6 s.12B(8)], [S68], [S69]). Same question for a Scottish taxpayer's savings counted against the UK limits (§2.9).
- **Q7. NMPA 2028 for people aged 55–56 on 6 April 2028.** Must a drawdown or UFPLS that started before 6 April 2028 stop until 57? Sources read state only the age switch [S36; S37].
- **Q8. The two-year rule.** HMRC's manual says it ends for payments from 28 October 2026 [S63–S65]; Budget 2026 says Finance Bill 2026-27 will do it [S32]; gov.uk's citizen page still states it [S61]. No effect on the model's numbers (§6.2).
- **Q9. Lump sum death benefits above the LSDBA.** Budget 2026 proposes changing how the excess is charged, retrospectively [S32 measure 1.17].
- **Q10. Inflation-linked annuity and the MPAA.** Is an RPI- or CPI-linked lifetime annuity one that "cannot decrease except in prescribed circumstances" [S56] (SI 2006/568, not read)? Decides whether `escalation: Inflation` sets `mpaa_triggered`.
- **Q11. The birthday and death month convention** (§1 point 3): open in the birthday month, or the month after?
- **Q12. Allocating the personal allowance in 2026/27.** s.25(2) requires the allocation that gives the least tax [S11]. May the pack set it against NSND first, then savings, then dividends, or must it search?
- **Q13. The Pension Tax Allowance** (§2.10) is proposed for 2027-28 to 2029-30. Model it if Finance Bill 2026-27 enacts it, or list it as a limitation?
- **Q14. Small source discrepancies:** "Over £125,141" [S24] vs "Over £125,140" [S25; S33]; PTM173000's legislation references don't match the statute's numbering (see Q19); [S33] says "Pensions Tax Allowance" and £13,037 where [S35] says "Pension Tax Allowance" and £13,036.40.
- **Q15. Inherited pensions** (docs/07 conflict, §6.4): model at 1.0 or not?
- **Q16. The £100,000 income limit after the freeze.** Not in the s.57 indexation list as read [S13]. Confirm that it stays at £100,000.
- **Q17. Low Earner's Pension Payment** [S60]: the current page gives no amount; a 2022 policy paper gives a formula (relief not already received at the basic rate) [S70]. Recommend listing as not modelled.
- **Q18. Scottish status for part of a year.** [S30] and [S31] give status "for" a tax year; the spec reads that as one status for the whole year with no apportionment, but no source read says so in terms (§2.2).
- **Q19. ITEPA section numbers: the statute and PTM disagree.** On legislation.gov.uk, s.637P is headed "Individual's lump sum allowance" (£268,275) [S44], s.637Q "Availability of individual's lump sum allowance" [S45] and s.637R "Individual's lump sum and death benefit allowance" (£1,073,100) [S46]. PTM173000 instead cites s.636Q for the LSA, s.637R for relevant benefit crystallisation events and s.637S for the LSDBA [S41]; PTM171000 cites ss.637P and 637Q [S39]; PTM172000 cites s.637S for the relevant lump sums [S40]. The spec follows the statute, because the section headings and amounts on legislation.gov.uk are the law and the manual is guidance; s.637S itself was not read. No figure depends on which numbering is right.

---

## 10. What part 1 doesn't model (for the "What it doesn't model" section in part 2)
- The 1–5 April overlap (§1).
- Protected pension ages, uniformed services schemes and ill-health early access (§3.1).
- Protections of the LSA and LSDBA, enhancement factors, and pre-2006 lump sum rights (§3.3).
- The PCLS timing window; PAYE emergency coding of a first withdrawal (§3.4, §3.5).
- Scheme pensions from small schemes, capped drawdown, short-term annuities, stand-alone lump sums, trivial commutation and small-pot lump sums (§3.7).
- The Low Earner's Pension Payment (§5.3).
- Gift Aid (it would extend the bands and reduce ANI like relief at source).
- The special lump sum death benefits charge, the continuing-account phase of an inherited ISA and the APS time limits, and inheritance tax on pensions from 6 April 2027 and on ISAs (§6).
- Part-year Scottish or Welsh status (§2.2).

---

## 11. Part 2 will cover
Everything else in Appendix C, from primary sources, in the same form:
- State Pension: forecast amount or qualifying years, State Pension age by date of birth and the rises in progress †, deferral, the triple lock as an assumption, pre-2016 pensions entered as an amount, no inheritance in most cases.
- Defined benefit schemes as entitlements: final salary and CARE, revaluation, indexation, spouse's pension, commutation (using §3.3), bridging pensions.
- ISAs: the subscription limit, the Cash ISA limit from April 2027 (Budget 2026 says it stays at £20,000 by secondary legislation [S32 measure 2.5], to verify), and the Lifetime ISA † (bonus, age limits, withdrawal charge, including the Budget 2026 change for properties over the cap [S32 measure 2.4]).
- Capital gains tax: the annual exempt amount and rates, general investment accounts with cost basis, property sales (private residence relief; residential rates †).
- Pension contributions: the annual allowance and its taper †, the full MPAA test with the alternative annual allowance (§3.7), carry-forward as a limitation, the end of relief at 75, employer contributions and salary sacrifice.
- Savings and dividend allowances in full (the figures are used in §2 already), Marriage Allowance (model or limit), and the property income rules in detail.
- Milestones: NMPA (§3.1), State Pension age, age 75.
- Targets in full.
- National Insurance as a limitation.
- The complete "What it doesn't model" section, including §10.
