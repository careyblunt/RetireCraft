# UK rule specification

**Parts 1 and 2.** Issue #9. Part 1 (PR #12) covers decumulation and the income tax structure (§1–§6). Part 2 covers the rest of docs/07 Appendix C (§11–§20). The shared back matter is §7 (Appendix E), §8 (where the traits fall short), §9 (open questions) and §10 (what the pack doesn't model).

**Contents.** §0 Sources · §1 The tax year · §2 Income tax structure · §3 Pension access · §4 Taxable withdrawals and the bands · §5 Contributions: relief at source and net pay · §6 On death · **§11 State Pension** · **§12 Defined benefit schemes** · **§13 ISAs and the Lifetime ISA** · **§14 Capital gains tax, accounts with a cost basis, and property sales** · **§15 Pension contributions: limits, the annual allowance and its taper, employer contributions** · **§16 Savings, dividends, Marriage Allowance and property income** · **§17 National Insurance** · **§18 Milestones** · **§19 Targets** · **§20 Scheduled changes and proposals found in part 2** · **§21 Default assumptions for a new plan** · **§22 Life expectancy default for a new plan** · **§23 Stated defaults for pension questions left unanswered** · §7 Appendix E · §8 Seams · §9 Open questions · §10 What it doesn't model.

Part 1's section numbers are kept, so that references to "uk.md §8 S1" or "§9 Q5" from docs/07 and from issues stay valid. Part 2's rule sections are numbered from §11 and placed before the back matter.

This is the cited source of truth for the UK pack (docs/07 P4, R4, R21, Appendix C). It contains no code and no figures file. Every rule and figure carries a citation `[Sn]` to the source list in §0, with the section or paragraph read. **Every source was read on 2026-12-02.** Nothing here is taken from memory. Where a source could not be fetched, or a point could not be confirmed, the item is left open and listed in §9.

**Conventions**
- **†** marks an item that docs/07 Appendix C flags for particular care. The lead reads every † item against its source (§16.2).
- **Model at 1.0** says which hook in docs/07 §6.1 the rule belongs to, and what pack state it needs. **⚠ Seam** marks something the §6 traits seem unable to express as written. §8 collects them.
- **Law / proposed.** "Law" means enacted legislation, or HMRC guidance describing enacted legislation. "Proposed" means announced (for example in Budget 2026) but not law on 2026-12-02. Proposed items are **not** scheduled changes (§6.4); they are listed in §20 and not modelled. Built-in figures are law or made orders only.
- **Amounts.** "Taxable income" means income after allowances (ITA 2007 s.23 Step 3). Band limits below are always limits on taxable income. gov.uk's tables that show bands as total income (for example "£12,571 to £50,270") assume the standard personal allowance, which is wrong above £100,000; a Verifier must use the limits on taxable income.
- **Rounding.** The only statutory rounding found for part 1 is the personal allowance after the taper, rounded **up** to a whole pound [S12 s.35(3)]. No rounding rule for tax itself was read; the model computes tax in `f64` without rounding (P8).
- **Open Government Licence.** Rules are stated in our own words. One phrase of legislation is quoted, in §5.2, because its exact wording matters; it carries the attribution statement and an `ATTRIBUTION.md` row (R24). Rates and thresholds are facts and are cited, not quoted. Part 2 quotes nothing, so it adds no `ATTRIBUTION.md` row.
- **How part 2's sources were read.** Pages were fetched on 2026-12-02 and read through a text extractor. Where a statutory formula is printed only as an image, the spec says so and takes the formula from the XML of the same page or from HMRC's manual, naming which. The Citation Checker should open each formula against the printed page.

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
| S19 | Finance Act 2026 s.6, property income rates (inserts new ITA 2007 ss.6D, 11CA, 16A and 17A, and new subsection s.25(3A); s.11CB, the Welsh property rates, is inserted by Schedule 1) | https://www.legislation.gov.uk/ukpga/2026/11/section/6/enacted | — |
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
| | **Part 2** | | |
| S71 | gov.uk, "The new State Pension: what you'll get" | https://www.gov.uk/new-state-pension/what-youll-get | none shown |
| S72 | DWP, "Proposed benefit and pension rates 2027 to 2028" | https://www.gov.uk/government/publications/benefit-and-pension-rates-2027-to-2028/proposed-benefit-and-pension-rates-2027-to-2028 | published 11 November 2026 |
| S73 | Government Actuary's Department, "Budget 2026: a GAD technical bulletin" | https://www.gov.uk/government/publications/budget-2026-a-gad-technical-bulletin/budget-2026-a-gad-technical-bulletin | published 30 October 2026 |
| S74 | Pensions Act 1995 Schedule 4 Part 1 para 1, pensionable age (as amended) | https://www.legislation.gov.uk/ukpga/1995/26/schedule/4 | up to date to 27 November 2026; no outstanding effects on para 1 |
| S75 | Pensions Act 2014 s.26, increase in pensionable age to 67 (amends S74) | https://www.legislation.gov.uk/ukpga/2014/19/section/26 | no outstanding effects |
| S76 | Pensions Act 2014 s.3, full and reduced rate (formula read from the page's XML, `/data.xml`) | https://www.legislation.gov.uk/ukpga/2014/19/section/3 | in force 6 April 2016 |
| S77 | Pensions Act 2014 s.4, transitional rate | https://www.legislation.gov.uk/ukpga/2014/19/section/4 | no outstanding effects |
| S78 | Pensions Act 2014 s.17, effect of deferral | https://www.legislation.gov.uk/ukpga/2014/19/section/17 | no outstanding effects |
| S79 | State Pension Regulations 2015 (SI 2015/173) reg 10 (deferral percentage), reg 12A (deferral in periods where the rate changes other than by uprating) and reg 13 (minimum qualifying years) | https://www.legislation.gov.uk/uksi/2015/173/regulation/10 ; https://www.legislation.gov.uk/uksi/2015/173/regulation/12A ; https://www.legislation.gov.uk/uksi/2015/173/regulation/13 | no outstanding effects |
| S80 | gov.uk, "Delay (defer) your State Pension: if you reach State Pension age on or after 6 April 2016" | https://www.gov.uk/deferring-state-pension/if-you-reach-state-pension-age-on-or-after-6-april-2016 | none shown |
| S81 | DWP, "Your State Pension explained" | https://www.gov.uk/government/publications/your-new-state-pension-explained/your-state-pension-explained | updated 6 April 2026 (its own disclaimer says "correct as of April 2019") |
| S82 | gov.uk, "The new State Pension: inheriting or increasing State Pension from a spouse or civil partner" | https://www.gov.uk/new-state-pension/inheriting-or-increasing-state-pension-from-a-spouse-or-civil-partner | none shown |
| S83 | Social Security Administration Act 1992 s.150A, annual up-rating of basic pension etc. | https://www.legislation.gov.uk/ukpga/1992/5/section/150A | up to date to 27 November 2026 |
| S84 | DWP collection, "Third State Pension age review" | https://www.gov.uk/government/collections/third-state-pension-age-review | last updated 18 August 2025 |
| S85 | ITEPA 2003 s.577, UK social security pensions | https://www.legislation.gov.uk/ukpga/2003/1/section/577 | up to date to 2 December 2026 |
| S86 | gov.uk, "Tax when you get a pension" | https://www.gov.uk/tax-on-pension | none shown |
| S87 | gov.uk, "National Insurance and tax after State Pension age" | https://www.gov.uk/tax-national-insurance-after-state-pension-age | none shown |
| S88 | PTM062340, scheme pensions: stopping or reducing (bridging pensions) | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062340 | 30 November 2026 |
| S89 | Pensions Act 1995 s.51, annual increase in rate of pension | https://www.legislation.gov.uk/ukpga/1995/26/section/51 | up to date to 27 November 2026; outstanding effects from Pensions Act 2015 listed |
| S90 | Pension Schemes Act 1993 Schedule 3 para 2, revaluation percentages | https://www.legislation.gov.uk/ukpga/1993/48/schedule/3/paragraph/2 | up to date to 27 November 2026 |
| S91 | Occupational Pensions (Revaluation) Order 2026 (SI 2026/1243) | https://www.legislation.gov.uk/uksi/2026/1243/made | made 24 November 2026 |
| S92 | gov.uk, "Lifetime ISA" (overview) and "Who can open a Lifetime ISA" | https://www.gov.uk/lifetime-isa ; https://www.gov.uk/lifetime-isa/who-can-open-a-lifetime-isa | none shown |
| S93 | HMRC guidance, "Making Lifetime ISA withdrawal charges and charge-free withdrawals" | https://www.gov.uk/guidance/lifetime-isa-withdrawal-charges-and-charge-free-withdrawals | updated 28 October 2026 |
| S94 | Individual Savings Account Regulations 1998 (SI 1998/1870), Schedule (Lifetime ISA) | https://www.legislation.gov.uk/uksi/1998/1870/schedule | revised text |
| S95 | Individual Savings Account (Amendment) (No. 3) Regulations 2026 (SI 2026/1130) | https://www.legislation.gov.uk/uksi/2026/1130/made | made 27 October 2026, in force 29 October 2026 |
| S96 | Individual Savings Account (Amendment) (No. 2) Regulations 2026 (SI 2026/1018), and its Explanatory Memorandum; the revocation note is on the latest-version page | https://www.legislation.gov.uk/uksi/2026/1018/made ; https://www.legislation.gov.uk/uksi/2026/1018 ; https://www.legislation.gov.uk/uksi/2026/1018/pdfs/uksiem_20261018_en_001.pdf | made 10 September 2026; the page lists its revocation by SI 2026/1218 reg 12 as an effect yet to be applied |
| S97 | Individual Savings Account (Amendment and Revocation) Regulations 2026 (SI 2026/1218) | https://www.legislation.gov.uk/uksi/2026/1218/made | made 18 November 2026, in force 6 April 2027 |
| S98 | HMRC, "Tax-free savings newsletter 24 — October 2026" | https://www.gov.uk/government/publications/tax-free-savings-newsletter-24/tax-free-savings-newsletter-24-october-2026 | published 29 October 2026 |
| S99 | Taxation of Chargeable Gains Act 1992 (TCGA 1992) s.1H, rates for individuals | https://www.legislation.gov.uk/ukpga/1992/12/section/1H | up to date to 1 December 2026 |
| S100 | TCGA 1992 s.1I, gains above the unused basic rate band | https://www.legislation.gov.uk/ukpga/1992/12/section/1I | up to date to 1 December 2026 |
| S101 | TCGA 1992 s.1J, definitions for s.1I | https://www.legislation.gov.uk/ukpga/1992/12/section/1J | up to date to 1 December 2026 |
| S102 | TCGA 1992 s.1K, annual exempt amount | https://www.legislation.gov.uk/ukpga/1992/12/section/1K | up to date to 1 December 2026 |
| S103 | gov.uk, "Capital Gains Tax: rates" | https://www.gov.uk/capital-gains-tax/rates | none shown |
| S104 | HMRC Capital Gains Manual CG21204, available basic rate band | https://www.gov.uk/hmrc-internal-manuals/capital-gains-manual/cg21204 | 30 November 2026 (the page says it is not yet updated for the rates from 30 October 2024); re-read 2026-12-04 by the Implementer for #243, when the page showed 4 December 2026: "it is assumed the individual is not a Scottish or Welsh taxpayer", and relief at source (FA04/S192(4)) as one of two ways the band is extended |
| S105 | CG10246, rates of tax | https://www.gov.uk/hmrc-internal-manuals/capital-gains-manual/cg10246 | 30 November 2026 |
| S106 | TCGA 1992 s.104, pooling of securities | https://www.legislation.gov.uk/ukpga/1992/12/section/104 | up to date to 1 December 2026 |
| S107 | TCGA 1992 s.62 (death) and s.58 (spouses and civil partners) | https://www.legislation.gov.uk/ukpga/1992/12/section/62 ; https://www.legislation.gov.uk/ukpga/1992/12/section/58 | revised text |
| S108 | gov.uk, "Tax when you sell your home" | https://www.gov.uk/tax-sell-home | none shown |
| S109 | TCGA 1992 s.223, amount of private residence relief | https://www.legislation.gov.uk/ukpga/1992/12/section/223 | up to date to 1 December 2026 |
| S110 | gov.uk, "Tax when you sell property" and "Work out your gain" | https://www.gov.uk/tax-sell-property ; https://www.gov.uk/tax-sell-property/work-out-your-gain | none shown |
| S111 | FA 2004 s.228, annual allowance | https://www.legislation.gov.uk/ukpga/2004/12/section/228 | no outstanding effects |
| S112 | FA 2004 s.228ZA, tapered annual allowance | https://www.legislation.gov.uk/ukpga/2004/12/section/228ZA | no outstanding effects |
| S113 | PTM057100, tapered annual allowance | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm057100 | 30 November 2026 |
| S114 | FA 2004 s.227B, the alternative chargeable amount (the printed formula and the XML both read "AA − £10,000"; X is in the where-clause, as substituted by FA 2021 Sch 5 para 13(2) per the commentary) | https://www.legislation.gov.uk/ukpga/2004/12/section/227B | no outstanding effects |
| S115 | FA 2004 ss.188, 189, 190, relief for contributions | https://www.legislation.gov.uk/ukpga/2004/12/section/188 ; https://www.legislation.gov.uk/ukpga/2004/12/section/189 ; https://www.legislation.gov.uk/ukpga/2004/12/section/190 | no outstanding effects |
| S116 | gov.uk, "Tax on your private pension contributions: tax relief" | https://www.gov.uk/tax-on-your-private-pension/pension-tax-relief | none shown |
| S117 | gov.uk, "Tax on your private pension contributions: annual allowance" | https://www.gov.uk/tax-on-your-private-pension/annual-allowance | none shown (the page gives "£60,000 this tax year" without naming the year) |
| S118 | ITEPA 2003 s.308, employer contributions to registered schemes | https://www.legislation.gov.uk/ukpga/2003/1/section/308 | up to date to 1 December 2026 |
| S119 | National Insurance Contributions (Employer Pensions Contributions) Act 2026 (c. 15) | https://www.legislation.gov.uk/ukpga/2026/15/enacted | 29 April 2026 |
| S120 | ITA 2007 s.55B and s.55C, transferable allowance (Marriage Allowance) | https://www.legislation.gov.uk/ukpga/2007/3/section/55B ; https://www.legislation.gov.uk/ukpga/2007/3/section/55C | no outstanding effects |
| S121 | gov.uk, "Marriage Allowance" | https://www.gov.uk/marriage-allowance | none shown |
| S122 | Income Tax (Trading and Other Income) Act 2005 (ITTOIA 2005) ss.274A and 274AA, finance costs of residential lets | https://www.legislation.gov.uk/ukpga/2005/5/section/274A ; https://www.legislation.gov.uk/ukpga/2005/5/section/274AA | up to date to 26 November 2026 |
| S123 | HMRC guidance, "Tax-free allowances on property and trading income" | https://www.gov.uk/guidance/tax-free-allowances-on-property-and-trading-income | last updated 8 May 2019 |
| S124 | gov.uk, "National Insurance: how much you pay" | https://www.gov.uk/national-insurance/how-much-you-pay | none shown |
| S125 | Finance Act 2025 (c. 8) s.7, main rates of CGT; s.7(3) gives effect for disposals on or after 30 October 2024 | https://www.legislation.gov.uk/ukpga/2025/8/section/7 | read 2026-12-02 (added after the citation check) |
| S126 | DWP, "Third State Pension age review: independent report call for evidence" | https://www.gov.uk/government/calls-for-evidence/third-state-pension-age-review-independent-report-call-for-evidence | closed; ran 18 August – 24 October 2025 (added after the citation check) |
| S127 | Finance Act 2024 (c. 3) Schedule 9 paras 125–129, transitional provision for the lump sum allowances | https://www.legislation.gov.uk/ukpga/2024/3/schedule/9/paragraph/125 (and /126 to /129) | read 2026-12-03 (added after the citation check of #111: paras 125–127 and 129 by the Citation Checker, para 128 by the Implementer) |
| S128 | FA 2004 s.219, the lifetime allowance previously-used amount | https://www.legislation.gov.uk/ukpga/2004/12/section/219 | read 2026-12-03 by the Citation Checker (added after the citation check of #111) |
| S129 | PTM174300, transitional tax-free amount certificates | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm174300 | read 2026-12-03 by the Citation Checker (added after the citation check of #111) |
| S130 | Pensions Act 2014 s.5, transitional rate, and Schedule 2 para 4, uprating of the transitional rate and its excess (the protected payment) | https://www.legislation.gov.uk/ukpga/2014/19/section/5 ; https://www.legislation.gov.uk/ukpga/2014/19/schedule/2 | no outstanding effects |
| S131 | Registered Pension Schemes (Prescribed Manner of Determining Amount of Annuities) Regulations 2006 (SI 2006/568) reg 2, how a lifetime annuity's amount may vary | https://www.legislation.gov.uk/uksi/2006/568/regulation/2 | original version as made; the page applies no changes (read 2026-12-04 for #175) |
| S132 | Registered Pension Schemes (Miscellaneous Amendments) Regulations 2011 (SI 2011/1751) reg 10, amending SI 2006/568 reg 2(4) only | https://www.legislation.gov.uk/uksi/2011/1751/regulation/10 | as made (read 2026-12-04 for #175) |
| S133 | FA 2004 s.227G(7)–(8), flexible annuity contracts, and Schedule 28 para 3(1)(d) and (1A), lifetime annuities | https://www.legislation.gov.uk/ukpga/2004/12/section/227G ; https://www.legislation.gov.uk/ukpga/2004/12/schedule/28/paragraph/3 | s.227G: no known outstanding effects (read 2026-12-04 for #175) |
| S134 | ITA 2007 s.11D, income charged at the savings rates; s.11D(6), a Scottish taxpayer's savings read as if they were not a Scottish taxpayer | https://www.legislation.gov.uk/ukpga/2007/3/section/11D | read 2026-12-04 by the Implementer for #243; cited by the Verifier (D5) and the Citation Checker |
| S135 | ITA 2007 s.13, income charged at the dividend rates; s.13(5), the same assumption for dividends | https://www.legislation.gov.uk/ukpga/2007/3/section/13 | read 2026-12-04 by the Implementer for #243; cited by the Verifier (D5) and the Citation Checker |
| S136 | ITA 2007 s.6, the main rates, among them "the higher rate" and "the additional rate" | https://www.legislation.gov.uk/ukpga/2007/3/section/6 | read by the Verifier for #78 part 2 (D5); not re-read for #243 |
| S137 | ITA 2007 s.414(2)(b), Gift Aid: the basic and higher rate limits, and for a Scottish taxpayer the Scottish limits too | https://www.legislation.gov.uk/ukpga/2007/3/section/414 | read by the Verifier for #78 part 2 (D5); not re-read for #243 |
| S138 | SI 2015/1810 (Scottish Rate of Income Tax (Consequential Amendments) Order 2015) art 3(4), adding the Scottish rates to FA 2004 s.192(4) | https://www.legislation.gov.uk/uksi/2015/1810/article/3 | read by the Verifier for #78 part 2 (D5); the s.192 page's annotation F5 names it (read 2026-12-04 by the Implementer for #243) |
| S139 | SI 2017/468 (Scotland Act 2016 (Income Tax Consequential Amendments) Regulations 2017) reg 3: reg 3(2) takes the Scottish rates out of FA 2004 s.192(4); reg 3(3) inserts s.192(4A) | https://www.legislation.gov.uk/uksi/2017/468/regulation/3 | as made; read 2026-12-04 by the Implementer for #243; cited by the Verifier (D5) |
| S140 | SI 2018/459 (Scottish Rates of Income Tax (Consequential Amendments) Order 2018) art 3(2): inserts "that is above the Scottish basic rate limit" into FA 2004 s.192(4A), from 6 April 2018 | https://www.legislation.gov.uk/uksi/2018/459/article/3 | as made; read 2026-12-04 by the Implementer for #243. Article 3 has no paragraph (3): the amendment is art 3(2) |
| S141 | SI 2019/201 (Devolved Income Tax Rates (Consequential Amendments) Order 2019), inserting FA 2004 s.192(4B), the Welsh rates | https://www.legislation.gov.uk/uksi/2019/201 | cited by the Verifier and the Citation Checker (D5); the s.192 page's annotation F10 names it (read 2026-12-04 by the Implementer for #243) |
| S142 | PTM056120, "Annual allowance: tax charge: rate of tax charge: terms used" | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm056120 | 30 November 2026; read 2026-12-04 by the Implementer for #243; cited by the Citation Checker (D5). It says a relief-at-source contributor "will have an increased basic rate limit" and that the basic and higher rate limits are increased by the gross contribution; it does not say which limits move for a Scottish taxpayer |
| S143 | FCA Handbook, Conduct of Business Sourcebook (COBS), whole-sourcebook PDF; COBS 13 Annex 2 (Projections) 1.2R, 2.2R, 2.3R, 2.4R, 2.5R, 2.6R | https://api-handbook.fca.org.uk/files/sourcebook/COBS.pdf (the page https://www.handbook.fca.org.uk/handbook/COBS/13/Annex2.html renders only in a browser, so the PDF was read) | "last updated in September 2026"; read 2026-12-06 by the Rule Researcher for #394 |
| S144 | FCA 2018/2, Conduct of Business Sourcebook (Projections) (Amendment No 2) Instrument 2018: the COBS 13 Annex 2 2.5R inflation rates, in force 6 April 2019 | https://www.handbook.fca.org.uk/instrument/2018/FCA_2018_2.pdf | made 18 January 2018; read 2026-12-06 for #394 |
| S145 | FSA PS12/17, "Product projections and transfer value analysis", with instrument FSA 2012/63: the COBS 13 Annex 2 2.3R rates, in force 6 April 2014 | https://www.fca.org.uk/publication/policy/ps12-17.pdf | November 2012; read 2026-12-06 for #394 |
| S146 | FCA Economics Department and PwC, "Rates of return for FCA prescribed projections": §1 "Key principles", §2, §6 and §8 | https://www.fca.org.uk/publication/research/rates-return-fca-prescribed-projections.pdf | September 2017; read 2026-12-06 for #394 |
| S147 | FCA 2026/64, Conduct of Business (Interactive Pension Simulations) Instrument 2026: COBS 19 Annex 7.3R and 7.5G (rates of return), 7.14R–7.15G (inflation) and 7.38G(2) (the COBS 13 Annex 2 2.3R differential) | https://api.prod.handbook.fca.org.uk/files/instrument/GLOSSARY-COBS-PDCOB/FCA%202026/64-2026-09-25.pdf | in force 25 September 2026; read 2026-12-06 for #394 |
| S148 | FRC, AS TM1: Statutory Money Purchase Illustrations, version 5.2, Part C.2 (C.2.3, C.2.4, C.2.8, C.2.9, C.2.11, C.2.15, C.2.16, C.2.21) | https://media.frc.org.uk/documents/AS_TM1_Statutory_Money_Purchase_Illustrations_v5.2.pdf | February 2026; effective for illustration dates on or after 6 April 2026; read 2026-12-06 for #394 |
| S149 | FRC, "Consultation on AS TM1 v5.3 (October 2026)", consultation paper §2.5–§2.10 | https://www.frc.org.uk/consultations/consultation-on-as-tm1-v53-october-2026/ ; paper: https://www.frc.org.uk/documents/9947/AS_TM1_Consultation_October_2026_gegL7r1B.pdf | published 26 October 2026, closed 27 November 2026; read 2026-12-06 for #394 |
| S150 | HM Treasury, "Remit for the Monetary Policy Committee", Budget 2026: the Chancellor's letter to the Governor of the Bank of England | https://assets.publishing.service.gov.uk/media/6ae0f741779378370fd80a8f/Remit_for_the_Monetary_Policy_Committee_-_Budget_2026.pdf | 28 October 2026; read 2026-12-06 for #394 |
| S151 | OBR, "Where can I find your latest forecasts?": the October 2026 forecast, CPI row of Table 1.7 | https://obr.uk/faq/where-can-i-find-your-latest-forecasts/ | the page shows only its FAQ date, 10 May 2016, not when the table was last updated; it carries the October 2026 forecast; read 2026-12-06 for #394 |
| S152 | FRC, "AS TM1 – accumulation rates assumptions: technical analysis as at 30 September 2026": §1.9, §5.5 (prudence adjustment) and §5.13 with footnote 2 (geometric average returns) | https://www.frc.org.uk/documents/9946/AS_TM1_Technical_Analysis_October_2026_05oSaVas.pdf | October 2026; read 2026-12-06 for #394 |
| S153 | ONS, "Past and projected period and cohort life tables: 2024-based, UK, 1981 to 2074", statistical bulletin: §1 main points, the definitions of period and cohort life expectancy, and the calculator in §2 | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/bulletins/pastandprojecteddatafromtheperiodandcohortlifetables/2024baseduk1981to2074 | released 15 May 2026; next release "to be announced"; read 2026-12-06 by the Rule Researcher for #398 |
| S154 | ONS dataset "Expectation of life, principal projection, UK", 2024-based edition, file `ukppp24ex.xlsx`: tabs "males cohort ex" and "females cohort ex" (named "Males cohort eₓ" and "Females cohort eₓ" in its table of contents; rows: exact age 0 to 100; columns: calendar year 1981 to 2074), and the "Methodology" and "Terms and conditions" sheets | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/datasets/expectationoflifeprincipalprojectionunitedkingdom (file: https://www.ons.gov.uk/file?uri=/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/datasets/expectationoflifeprincipalprojectionunitedkingdom/2024based/ukppp24ex.xlsx) | published 15 May 2026; xlsx, 253.9 KB; read 2026-12-06 for #398 |
| S155 | ONS dataset "Mortality rates (qx), principal projection, UK", 2024-based edition, file `ukppp24qx.xlsx`: tabs "males period qx", "females period qx" (columns: calendar year 1981 to 2074), "males cohort qx", "females cohort qx" (columns: year of birth 1981 to 2074), and the "Methodology" tab (qₓ per 100,000; calendar-year rates; ages 0 to 100) | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/datasets/mortalityratesqxprincipalprojectionunitedkingdom (file: …/2024based/ukppp24qx.xlsx) | published 15 May 2026; read 2026-12-06 for #398 |
| S156 | ONS dataset "Numbers surviving at exact age x (lx), principal projection, UK", 2024-based edition, file `ukppp24lx.xlsx`: tabs "males cohort lx" and "females cohort lx" (columns: year of birth 1981 to 2074) | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/datasets/numberssurvivingatexactagelxprincipalprojectionunitedkingdom (file: …/2024based/ukppp24lx.xlsx) | published 15 May 2026; xlsx, 443.5 KB; read 2026-12-06 for #398 |
| S157 | ONS, "Life expectancy calculator" (article page, with its related-data page naming S154 and the life tables dataset) | https://www.ons.gov.uk/peoplepopulationandcommunity/healthandsocialcare/healthandlifeexpectancies/articles/lifeexpectancycalculator/2019-06-07 | "Last updated: 22 July 2026"; read 2026-12-06 for #398 |
| S158 | ONS, the calculator itself, embedded in S157: "How long will your pension pot need to last?" (its result labels and its configuration file, which sets `probabilityMode: "targetAges"`; its data files: `lib/table1_male.csv` and `lib/table1_female.csv`, eₓ by year of birth, checked against S154 for those born 1959 and 1961 at 65; and `lib/table2_male_QX.csv` and `lib/table2_female_QX.csv`, qₓ with rows for calendar years 1951 to 2209 and ages 0 to 125, which match S155's period qₓ to within 0.005 for 1981 to 2074) | https://www.ons.gov.uk/visualisations/dvc221/index.html | no date shown; read 2026-12-06 for #398. The page's text, its configuration file (for the names of its data files) and the result sentences in its script were read; its method was not studied |
| S159 | ONS, "Previous releases for Past and projected period and cohort life tables" | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/bulletins/pastandprojecteddatafromtheperiodandcohortlifetables/previousreleases | read 2026-12-06 for #398 |
| S160 | ONS, "Period and cohort life expectancy explained" (methodology) | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/methodologies/periodandcohortlifeexpectancyexplained | 19 January 2023; read 2026-12-06 for #398 |
| S161 | ONS, "National life tables – life expectancy in the UK: 2022 to 2024", statistical bulletin (period tables) | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/bulletins/nationallifetablesunitedkingdom/2022to2024 | released 10 December 2025; read 2026-12-06 for #398 |
| S162 | ONS dataset "Life tables, principal projection, UK", 2024-based edition, file `lttemplateuk2024finalupdated.xls`: period and cohort life tables, single year of age 0 to 100. S157 names it as the data for the chances of living to different ages | https://www.ons.gov.uk/peoplepopulationandcommunity/birthsdeathsandmarriages/lifeexpectancies/datasets/lifetablesprincipalprojectionunitedkingdom | published 15 May 2026; xls, 1.4 MB; corrected 27 July 2026 (notes on the historical date ranges; hence `…finalupdated.xls`); dataset page read 2026-12-06 for #398, the file not opened |
| S163 | FCA, "Retirement income market data 2025/26" (page and the underlying data workbook `retirement-income-underlying-data-2025-26.xlsx`: Table 1, "Overview - pots accessed for the first time", the two half-years April 2025 – March 2026; and its "Retirement Income Methodology" sheet) | https://www.fca.org.uk/data/retirement-income-market-data-2025-26 (workbook: https://www.fca.org.uk/publication/data/retirement-income-underlying-data-2025-26.xlsx) | first published 24 September 2026, last updated 2 December 2026; read 2026-12-13 for #430 |
| S164 | OBR, "Fiscal risks and sustainability – July 2026": Table 2.1 (long-term assumptions: average earnings growth 3.7% a year, labour productivity growth 1.4% a year), para 1.22 (the triple lock assumed to stay) and para 3.51 (its definition) | https://obr.uk/frs/fiscal-risks-and-sustainability-july-2026/ | published 7 July 2026; read 2026-12-13 for #430 |
| S165 | DWP, Explanatory Memorandum to the Occupational Pensions (Revaluation) Order 2026 (SI 2026/1243), paras 4.1, 5.1–5.12, 6.1–6.3 | https://www.legislation.gov.uk/uksi/2026/1243/pdfs/uksiem_20261243_en_001.pdf | read 2026-12-13 for #430, through a text extractor |
| S166 | Pension Schemes Act 1993 Schedule 3 para 1(1C)–(1D) (which accrual takes the higher and lower revaluation percentages; the textual note gives the 2008 Act commencement day as 6.4.2009) and para 2(3), (3A) | https://www.legislation.gov.uk/ukpga/1993/48/schedule/3 | read 2026-12-13 for #430 |
| S167 | HM Treasury, "Public service pensions increase 2026" | https://www.gov.uk/government/publications/public-service-pensions-increase-2026 | published 26 February 2026; read 2026-12-13 for #430 |
| S168 | Social Security Administration Act 1992 s.150, annual up-rating of benefits: s.150(1)(p), (2)(a), (3) | https://www.legislation.gov.uk/ukpga/1992/5/section/150 | read 2026-12-13 for #430 |
| S169 | Pensions UK (formerly the PLSA), "Retirement Living Standards update shows the nation is not saving enough" (2026 update, calculated by the Centre for Research in Social Policy, Loughborough University), and the Retirement Living Standards home page (the figures, and the note that they assume the home is owned outright) | https://retirementlivingstandards.org.uk/news/2026-rls-update ; https://www.retirementlivingstandards.org.uk/ | published 3 June 2026; read 2026-12-13 for #431 |
| S170 | DWP, "Households Below Average Income: Background Information and Methodology report FYE 2025": §3.4 (income definition) and §8 (equivalisation), Table 4 and Figure 2 | https://www.gov.uk/government/statistics/households-below-average-income-for-financial-years-ending-1995-to-2025/households-below-average-income-background-information-and-methodology-report-fye-2025 | published 26 March 2026; read 2026-12-13 for #431 |

S143–S152 were read on 2026-12-06, not 2026-12-02, for §21.

S153–S162 were read on 2026-12-06, not 2026-12-02, for §22.

S163–S170 were read on 2026-12-13, for §21.7 and §23. S83 was re-read on 2026-12-13 for §23.3.

**Not used, and why.** HMRC's developer "tax calculation" guide (developer.service.hmrc.gov.uk) returned no readable text, so its allocation order is not relied on. The UK Parliament bills site is not on the allowed source list, so the status of Finance Bill 2026-27 is taken only from what [S32] says about it (§9 Q2).

---

## 1. The tax year and the April 1–5 approximation (§5.1, §19 q8)

**Rule.** A tax year begins on 6 April and ends on the following 5 April. "The tax year 2026-27" is the year beginning 6 April 2026 [S1 s.4(3)–(4)].

**What the model does.** The pack's `FiscalYear` starts in month 4. Period *k* covers April of year *y* to March of *y*+1 and is labelled "*y*/*yy*+1" (docs/07 §5.1).

**What the approximation changes.** Each is listed on the limitations screen (§10).
1. **Income on 1–5 April** is counted in the tax year that starts that month, though it belongs to the year before. Streams accrue by month, so about 5/30 of April's flow lands in the wrong year. Bands and allowances are not scaled for this.
2. **Law that starts on 6 April** (every rate change, the 2028 minimum pension age) applies from 1 April in the model. For the minimum pension age (§3.1) the six days fall in the same period as the change, so the period result is unaffected apart from flows on 1–5 April 2028.
3. **Birthdays and deaths on a day.** Pension access (55 or 57) starts on the birthday, and the death-benefit test turns on whether the member had reached 75 on the day of death (§6). The model has months. The pack reads the full date of birth (docs/07 §5.1), but must choose how a month that contains the birthday is treated. **Decided (§9 Q11):** open in the birthday month. The two candidates were:
   - *open in the birthday month*: allows up to 30 days of access the law does not, and treats a death in the 75th-birthday month as after 75 or before 75 depending on the death day, which the model doesn't have;
   - *open from the month after the birthday, unless the birthday is the 1st*: never allows access early, but delays it by up to a month.
4. **Scottish status** is fixed for a whole tax year (§2.2). The model takes the region at the end of a period (docs/07 §7.7), so the timing of a move can differ from the law's test.

**Model at 1.0.** `Jurisdiction::fiscal_year()` returns month 4. `tax_year_label`. Milestones (§3.1) carry the day-level date in their label even though they resolve to a month. Pack state: none.

**Whole-period access (Orchestrator ruling on #101).** `access` gives one answer for a whole period, so it is `Open` only if access is open for all of it. The pack decides it on the period's first day (6 April for a tax year, the 1st of the month for a stub): an opening, such as reaching the minimum pension age (§3.1) or 60 for the Lifetime ISA (§13.3), takes effect from the first period that starts on or after the birthday, and a closure from the first period that starts on or after its date. The 2028 rise starts on 6 April, a period start, so 2028/29 is closed for those it catches. This errs toward later access: never earlier than the law allows, but up to a year late (§10). Milestones stay day-level facts and say from which period access follows.

---

## 2. Income tax structure

### 2.1 The individual is the unit
Each person is taxed on their own income, with their own personal allowance and bands (docs/07 §6.2). Nothing in part 1 joins a couple's income. Marriage Allowance, the one rule that links them, is in §16.3.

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

At Steps 2 and 3, reliefs and allowances are set against the components in whichever way gives the **greatest reduction in tax** [S11 s.25(2)], and only so far as there is income to absorb them [S11 s.25(4)]. **From 2027-28** this is subject to a new rule: so far as possible, they must be set against income other than property, savings and dividend income first [S11 s.25(3A); inserted by S19 s.6(6), and in force for 2027-28 onwards by S19 s.6(8); S11 shows both in its note F4 and displays s.25(3A) as prospective text].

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
- **Indexation once the freeze ends.** After 2030-31, s.57 indexes the personal allowance by the September CPI, rounding up to a multiple of £10 [S13 s.57(2)–(3)]. The section applies only "if the consumer prices index for the September before the start of a tax year is higher than it was for the previous September" [S13 s.57(2)], so in a year when CPI falls or stays flat the allowance is unchanged, and in the next year of a rise it rises by that year's rise from the unchanged amount. It ratchets; it does not follow the price level. The same holds for the basic rate limit [S9 s.21(1), (3)] and the starting rate limit for savings [S9 s.21(1), (3A)] (§2.12). Verifier finding D3 (#174). The list of amounts that s.57 indexes, as read, does not include the £100,000 income limit in s.35(2). So the £100,000 appears not to be indexed. Confirmed (§9 Q16): it stays at £100,000.
- **Marginal rate in the taper.** Between £100,000 and £125,140 of ANI each extra £1 of income removes 50p of allowance, so the marginal rate is the band rate × 1.5. This is not a cliff (docs/07 §6.3).

**Model at 1.0.** `tax`, per person. Needs ANI, so `tax` needs that person's gross relief-at-source contributions for the year (§5.2). `targets()`: "personal allowance" and "taper start" are per-person targets (Appendix C). Pack state: `ras_gross[person][tax_year]`.

### 2.6 Rates and bands: England, Wales and Northern Ireland
All limits are on **taxable income** (after the personal allowance).

| Figure | 2026/27 | 2027/28 | Status and source |
|---|---|---|---|
| Basic rate limit (BRL) | £37,700 | £37,700 | Law, frozen to 2030-31 [S2 s.10(5); S15 s.5(1),(3); S22 s.10(2),(4)] |
| Higher rate limit (HRL) | £125,140 | £125,140 | Law: twice the personal allowance plus the s.35(2) income limit, so 2 × £12,570 + £100,000 [S2 s.10(5A)] ((5B), on the Treasury order, is not needed for these years); figure shown for 2026/27 in [S24] and for both years in [S33] |
| Basic / higher / additional rate (NSND) | 20% / 40% / 45% | 20% / 40% / 45% | 2026/27 law [S16 s.2]. 2027/28 **not yet law**: [S32 measure 1.3] says Finance Bill 2026-27 will impose the 2027-28 charge and set the main rates, without giving percentages; the 20/40/45 figures for 2027/28 come from [S33] only. So 2026/27 is the latest built-in year until Finance Bill 2026-27 is enacted (§9 Q2) |
| Savings basic / higher / additional | 20% / 40% / 45% | **22% / 42% / 47%** (law) | 2026/27 [S16 s.3(2)]. 2027/28 [S18 s.5]. **Proposed 24% / 44% / 49%** [S32 measure 1.1; S33; S34], a proposal, not modelled and listed in §20 (§9 Q1). [S34]'s "current law" says FA 2026 s.5 set the 2027-28 rates but gives no percentages, and doesn't say the proposal replaces them |
| Property basic / higher / additional | main rates | **22% / 42% / 47%** (law) | 2027/28 [S20 s.7; S19 s.6(8)]. **Proposed 24% / 44% / 49%** [S32 measure 1.2; S33; S34], a proposal, not modelled and listed in §20 (§9 Q1). [S34] likewise cites FA 2026 s.7 without percentages |
| Dividend ordinary / upper / additional | 10.75% / 35.75% / 39.35% | 10.75% / 35.75% / 39.35% | Ordinary and upper raised from 8.75% and 33.75% for the tax year 2026-27 and subsequent tax years [S17 s.4(2)]; additional rate shown for 2026/27 in [S24] and for both years in [S33] |
| Starting rate for savings | 0% on up to £5,000 | 0% on up to £5,000 | Limit held at £5,000 for 2026-27 to 2030-31 with indexation off [S4 s.12(3) and its modification note; S9 note C20] |
| Savings allowance (savings nil rate) | £1,000 / £500 / nil | same | [S6 s.12B(2)–(4)]; [S33] shows the £1,000 and £500 for both years; the nil amount is from [S6] only |
| Dividend allowance (dividend nil rate) | £500 | £500 | [S7 s.13A(2)]; [S33] |

**Wales.** For 2026/27 [S27] lists Welsh bands of 0% to £12,570, then 20%, 40% and 45%, with the same boundaries that [S25] gives for the UK; [S27] itself doesn't say they match. Schedule 2 lets the Senedd set Welsh property rates [S21 Sch.2 Part 2] from a tax year the Treasury appoints by regulations, which must be after 2026-27, so 2027/28 at the earliest [S21 s.8(2)–(4)]; the regulations were not found. Wales is treated as rUK in part 1.

**Source discrepancy (immaterial).** [S24] shows the additional rate as "Over £125,141"; [S25] and [S33] show "Over £125,140". The statute sets the limit, and the model is continuous, so the model uses £125,140 [S2] (§9 Q14).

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

**2027/28: not published.** The Scottish Rate Resolution for 2027-28 had not been found on 2026-12-02. [S28] says the higher, advanced and top thresholds "are assumed to be maintained" in cash terms until 2028-29. That is a planning assumption by the Scottish Government, not law. **Decided (§9 Q4):** the pack follows [S28]: it holds the higher, advanced and top limits flat, as `ScheduledChange`s, indexes the other limits by the pack rule, and warns that the bands are not published.

**Scottish property income from 2027/28: unclear.** Schedule 2 lets the Scottish Parliament set different rates for property income, using the same limits as other income [S21 Sch.2 para 1, new Scotland Act s.80C(2BA)]. Commencement is by Treasury regulations, for a tax year after 2026-27 [S21 s.8(2)–(4)], and those regulations were not found. [S34] and [S32 measure 1.2] say the 2027/28 property rates apply in England, Wales and Northern Ireland, and that Scotland and Wales can set their own. Whether a Scottish taxpayer's property income in 2027/28 is taxed at Scottish rates, at Scottish property rates, or at UK property rates depends on those regulations. **Decided (§9 Q3):** Scottish rates (today's treatment), with a warning that commencement regulations may change it.

**Model at 1.0.** `tax`, selected by the person's region. `regions()` lists `eng`, `wls`, `nir`, `sct`. Figures: Scottish limits are not frozen by statute; they are set each year by resolution. Indexing them past 2026/27 is a scenario assumption, not law.

### 2.8 The order in which income uses the bands
- **Savings and dividends are the top slice.** Savings and dividend income are treated as the highest part of total income, with dividends above savings [S8 s.16(3)–(5)]. This applies for all income tax purposes except life-insurance top-slicing [S8 s.16(2)].
- **Property income from 2027/28** sits immediately below savings income (or immediately below dividends if there are no savings), and is the top slice if there are neither [S19 new ITA s.16A(3)–(4)].
- So the order from the bottom is: **NSND other than property → property (from 2027/28) → savings → dividends.**
- **Allowances are set against the bottom first in practice**, under the greatest-reduction rule (2026/27) and the s.25(3A) priority (2027/28) (§2.3). For 2026/27 the statute requires the most favourable allocation, not a fixed order. **Decided (§9 Q12):** the pack uses a fixed order: non-savings, non-dividend income first, then savings, then dividends. This is a simplification of s.25(2), listed in §10.
- **Starting rate for savings.** Savings income is charged at 0% on as much of it as falls within the first £5,000 of taxable income, where it would otherwise be charged at the basic rate [S4 s.12(1),(3)]. Because savings sit above NSND income, every £1 of other taxable income reduces the £5,000 by £1; with £17,570 or more of other income (with the standard allowance) none is left [S69].
- **Savings allowance.** Above the starting-rate limit, the next £A of savings is charged at the savings nil rate [S5 s.12A(3)–(4)]. £A is £1,000 if none of the person's income is higher-rate income, £500 if some is but none is additional-rate income, and nil if any is additional-rate income [S6 s.12B(2)–(4)]. Income that would have been charged at the higher or additional rate but for a nil rate counts [S6 s.12B(8)].
- **Dividend allowance.** The first £500 of dividend income is charged at the dividend nil rate [S7 s.13A(2)].
- **Nil-rate income still uses up band.** The statute frames the nil rates as rates charged on income that stays in total income, and s.12B(8) classifies a person by the band their nil-rate income would otherwise fall in [S6]. gov.uk tells people to add all interest and all dividends to other income to find their band [S68; S69], and its worked example puts the £500 of allowance dividends inside the basic-rate band [S68]. No source read says this in so many words, so the lead confirmed it (§9 Q6).

### 2.9 A Scottish taxpayer's savings and dividends
- NSND income uses the Scottish bands (§2.7). Savings and dividend income use the UK savings and dividend rates and the UK limits (BRL £37,700, HRL £125,140) [S26; S3 s.11A, which charges Scottish rates only on non-savings income]. Section 16(1)(za) decides only which part of a Scottish taxpayer's income is savings income [S8].
- Savings and dividends are still the top slice of total income (§2.8). Their position in the UK bands is found by counting the person's taxable NSND income below them.
- For the savings allowance, a Scottish taxpayer is classified by the rate their income would bear **as if they were not a Scottish taxpayer** [S6 s.12B(8)(a)(iv), (b)(iv)]. So a Scottish taxpayer paying 42% on NSND income between £31,092 and £37,700 of taxable income is still a basic-rate taxpayer for the savings allowance.
- No HMRC worked example of a Scottish taxpayer with savings or dividends was found. The reading above combines s.11A, s.12B(8) and s.16, and the lead confirmed it (§9 Q6).
- Whether relief at source extends the UK limits that govern their savings and dividends is not settled; the pack extends them and warns where it matters (§5.2, §9 Q5).

### 2.10 Proposed, not law: the Pension Tax Allowance
Budget 2026 proposes, for 2027-28 to 2029-30, a tax reduction for people who are above State Pension age, or reach it within the tax year, and whose total income is at most the full new State Pension (£13,036.40 in 2027-28). The reduction equals 20% of the gap between the full new State Pension and the personal allowance (up to £94 in 2027-28), withdrawn at £1 for every £3 of income above that level, and gone at £13,319. It applies to Scottish taxpayers at 20%, gives no refund, and is delivered without a claim [S35; S32 measure 1.4; S33]. It is to be legislated in Finance Bill 2026-27 [S32]. **Not a scheduled change.** **Decided (§9 Q13):** list it; model it only if enacted, through the yearly figures procedure. [S33] writes "Pensions Tax Allowance" and £13,037; the spec follows [S35], "Pension Tax Allowance" and £13,036.40 (§9 Q14). If enacted it is a Step 6 tax reduction in `tax`, and needs to know whether the person is above State Pension age or reaches it within the year (State Pension age, §11.2).

### 2.11 Computing a person's tax: the order of operations for a Verifier
For one person, one tax year *y*, after the period's streams, contributions and withdrawals have been settled:

1. **Components.** NSND = earnings (already net of net-pay pension contributions, §5.3) + State Pension + DB pension + annuity + taxable pension withdrawals + other taxable income; plus rental, which is NSND in 2026/27 and property income from 2027/28. Savings = interest. Dividends = dividends. Tax-free amounts are left out.
2. **Net income** = sum of components.
3. **ANI** = net income − *g*, where *g* is the gross relief-at-source contributions paid in *y* (§5.2).
4. **Personal allowance** PA = £12,570 if ANI ≤ £100,000; otherwise max(0, £12,570 − (ANI − £100,000)/2), rounded up to a whole £.
5. **Deduct PA** from the components. 2026/27: from NSND first, then savings, then dividends (§2.8, §9 Q12). 2027/28: from NSND other than property first, then from property, savings and dividends in the way that gives the least tax.
6. **Extend the limits** for relief at source (§5.2): rUK, BRL and HRL each + *g*; Scottish taxpayer, the Scottish basic limit and every Scottish limit above it each + *g*, and the UK basic and higher rate limits, which govern their savings and dividends, each + *g* too, a reading that is not settled, with the warning `uk.scottish_relief_extension_unsettled` where it changes the tax (§9 Q5, Q37, Q38).
7. **Stack** the taxable components from the bottom: NSND (other than property), then property (2027/28), then savings, then dividends.
8. **NSND tax** at the rUK or Scottish rates by band.
9. **Property tax** (2027/28) at the property rates by its position against the rUK limits (Scottish taxpayers: Scottish rates, §2.7, §9 Q3).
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

**Prices that fall (finding D3, #174).** The three indexed figures above step only in a year when CPI is higher: ITA 2007 s.57(2) (personal allowance) and s.21(1) (basic rate limit, s.21(3); starting rate limit for savings, s.21(3A)) apply "if the consumer prices index for the September before the start of a tax year is higher than it was for the previous September" [S13; S9]. The step is year on year, applied to the previous year's amount. In a year of a fall or no change the amount is unchanged; in the next rise it rises by that year's rise, so it ratchets above the price level. Example: prices -2% in 2031/32, then +3% in 2032/33: £12,570, £37,700, £5,000 in 2031/32; £12,950, £38,900, £5,150 in 2032/33. The pack tests "prices higher" on the price path's tax-year-start levels (`over_fiscal_years(y-1, y)`) as a stand-in for the September-on-September CPI comparison that the statute uses; on a noisy path the two can differ in a given year. The Scottish thresholds follow the pack's own indexing (`Indexing::Pack`) and can still fall with prices, because they are set by resolution, not by these sections. State Pension uprating is likewise under other rules and is not changed by this rule.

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

The savings and property rates for 2027/28 are the law (22% / 42% / 47%) and go in as `ScheduledChange`s. Budget 2026 proposes different figures for the same year; the proposal is listed in §20 and not modelled (§9 Q1). The main rates for 2027/28 are not yet law, so 2027/28 is not a built-in year until Finance Bill 2026-27 is enacted (§9 Q2). Part 2's scheduled changes and frozen figures are in §20.

---

## 3. Pension access

### 3.1 Normal minimum pension age †
- **Rule.** A registered scheme may not normally pay a member's pension or lump sum before normal minimum pension age (NMPA) [S37]. NMPA is **55** on and after 6 April 2010 and before 6 April 2028, and **57** on and after 6 April 2028 [S36 s.279(1)(a)(ii)–(iii)], [S37].
- **What it is measured against.** The member's age on the date of payment: access starts on the birthday.
- **The 2028 rise is a date, not a cohort.** The statute switches the age on 6 April 2028 for everyone. A person who turned 55 before that date but is under 57 on it loses the right to take benefits until 57, unless they have a protected pension age. Sources read do not say what happens to a drawdown or annuity already in payment for such a person. **Decided (§9 Q7):** funds already designated before 6 April 2028 keep paying, and new access waits until 57. The pack raises the warning `uk.nmpa_transition_unsettled`. The Verifier confirms this against FA 2022's transitional provisions.
- **Exceptions, not modelled at 1.0:** uniformed services schemes stay at 55 [S36 s.279(1)(b)]; ill-health early retirement [S37]; a protected pension age, which is scheme by scheme, and below 57 applies only where the member had an unqualified right under rules in place on 11 February 2021 and held it before 4 November 2021 [S38]; older protected pension ages from before 2006 [S37]. Scheme rules may also set a higher age [S37].

**Model at 1.0.** `access(ctx, acct)` returns `Closed` for a DC or SIPP account until a period that starts on or after the day the owner reaches the NMPA in force for that period, and `Open` afterwards (whole-period access, §1). It can therefore move from `Open` back to `Closed` for new access by someone aged 55–56 on 6 April 2028 (Appendix E case 8); funds already designated to drawdown before that date keep paying (§9 Q7). `milestones()` emits `uk.min_pension_age` per person, the first date on which they meet the NMPA in force on that date:
- 55th birthday before 6 April 2028 and 57th birthday on or before 6 April 2028: the 55th birthday;
- 55th birthday before 6 April 2028 but aged 55 or 56 on that date: the 55th birthday, then a note that access closes on 6 April 2028, and a second milestone on the 57th birthday;
- 55th birthday on or after 6 April 2028: the 57th birthday.

The pack test in docs/07 §6.1 (milestone date = first period in which `access` changes) must allow for the middle case, where `access` changes three times. The label says it depends on the scheduled change. Figures: a `ScheduledChange { from_tax_year: 2028, figure: nmpa, value: 57 }` with [S36]; not indexed. Pack state: none.

**Annuity purchase before NMPA.** `annuity_purchase` refuses (`uk.annuity_before_minimum_pension_age`) when `access` is not `Open` for the period, so a pension cannot buy an annuity before the NMPA in force. The one exception is funds already in drawdown (§9 Q7): then the amount may be at most the share in drawdown times the balance, and a larger one is refused, not shrunk (§3.1).

### 3.2 Crystallised and uncrystallised funds
- A DC pot is **uncrystallised** until funds are designated to drawdown, used to buy an annuity, or paid out as an uncrystallised funds lump sum. A member designates a chosen amount into a **flexi-access drawdown fund**; the rest of the pot can stay uncrystallised [S51; S52].
- A tax-free lump sum with drawdown (a PCLS, §3.4) can be taken only when funds first come out of uncrystallised rights; it cannot be taken again from a fund already designated, and no new PCLS arises when an existing drawdown fund buys an annuity [S47, on drawdown entitlement and on existing drawdown funds; S53].
- So one account holds two sub-balances with different rules: uncrystallised *U* and crystallised (drawdown) *C*.

**Model at 1.0.** `UkAccountFacts { crystallised }` (docs/07 §5.6). **⚠ Seam:** the core grows and charges the account balance as one number (docs/07 §7.1 step 10), and no hook tells the pack about growth or fees on a pension account. A crystallised *amount* in pack state therefore drifts away from the real split as soon as the balance grows. The pack can keep the crystallised **share** of the balance instead (growth and fees then fall on both parts in proportion, which matches how the two parts are invested in the same pot), updating the share in the effects of `characterise` and `annuity_purchase`. The data model in §5.6 names an amount, so this needs deciding at the seam (§8 S4).

### 3.3 The lump sum allowance and the lump sum and death benefit allowance †
- **Amounts.** Lump sum allowance (LSA) **£268,275** [S44 s.637P; S39]. Lump sum and death benefit allowance (LSDBA) **£1,073,100** [S46 s.637R; S40]. Both are fixed sums with no indexation provision in the sections read [S44; S46]; [S33] shows the same figures for 2026/27 and 2027/28. They are not set per tax year: they are lifetime allowances of the individual.
- **Per person across all schemes.** The allowance belongs to the individual [S39]. Each later event uses what is left after earlier events [S45 s.637Q(3)–(5)].
- **What uses the LSA.** Only the **tax-free part** of a pension commencement lump sum (PCLS) or an uncrystallised funds pension lump sum (UFPLS) ("relevant lump sums"), [S45 s.637Q(2), (5)–(6): the previously used amount is the sum of the non-taxable amounts], and stand-alone lump sums [S41; S39]. HMRC's example debits only the 25% tax-free element of a UFPLS [S42, example "Lilian"].
- **What uses the LSDBA.** The same tax-free amounts, plus serious ill-health lump sums and lump sum death benefits [S41; S40]. Excluded: charity lump sum death benefits and trivial commutation lump sum death benefits [S40; S62], and payments from rights that crystallised under FA 2004 s.216 [S62; S64]. [S41] also treats a lump sum death benefit paid in respect of rights that crystallised before 6 April 2024 as not a relevant lump sum death benefit.
- **Excess.** A lump sum above what is left is taxed at the person's marginal rate [S39; S40]. A PCLS can be paid only if the member has some LSA and some LSDBA left [S39; S40].
- **Before 6 April 2024.** For someone who took benefits before 6 April 2024, the standard transitional rule reduces the LSA by 25% of the lifetime allowance they had used, and the LSDBA by 25% of it (100% in two cases about ill-health and death lump sums), to no less than nil [S42; S43]. A person with evidence may instead get a certificate showing the tax-free lump sums actually taken, which are deducted instead [S42]. HMRC example: £100,000 of lifetime allowance used leaves £268,275 − £25,000 = £243,275 of LSA [S42, "George"].
  - **The statute** [S127]: para 125 sets the 25% LSA reduction; para 128(3)(b) and (5)(b) count 25% of the lifetime allowance previously-used amount [S128 s.219] against each allowance; para 128(6)(a)(zi) makes it **100%** for the LSDBA where that amount is equal to or greater than the member's lifetime allowance, and para 128(6)(a)(i)–(ii) does the same for a serious ill-health lump sum paid under 75 before 6 April 2024 or a death before that date.
  - **A percentage entered on the form** is turned into an amount at the standard lifetime allowance immediately before 6 April 2024, £1,073,100 [S127 para 129(4A); S128 s.219(4)–(5); S43, "Justin"]. The pack holds it as a fixed constant, not a yearly figure.
  - **Not modelled:** the transitional tax-free amount certificate [S127 paras 127, 129(1); S129], which replaces the 25% with the lump sums actually taken; and the 100% LSDBA case for a serious ill-health lump sum taken before 6 April 2024 (§10). The death case can't apply to a living planner.
- **Protections** (primary, enhanced, fixed, individual) can give higher allowances [S39]. Not modelled at 1.0 (docs/07 §15.3).

**Model at 1.0.** Read by `characterise` (UFPLS, PCLS) and `annuity_purchase` (tax-free share), and by `on_death` (LSDBA). Pack state per person: `lsa_used` and `lsdba_used` (lifetime), seeded from `UkPersonFacts::lump_sum_allowance_used` (docs/07 §5.6). The person form should let the user enter either the LSA already used or, for pre-2024 benefits, the lifetime allowance percentage used, which the pack converts by [S42]/[S43]. Not reset per tax year. `targets()`: "tax-free amount only" is the remaining tax-free entitlement.

**⚠ Seam (the most important finding):** the allowance is per person, but `characterise(ctx, acct, gross)` is called once per account, with pack state lent read-only, and its effects applied only after settle (docs/07 §6.1). When one person draws from **two** pots in the **same** period (Appendix E case 1, as soon as the drawdown order takes from both), the second call cannot see the allowance the first call used. Both calls would grant tax-free cash from the same remaining allowance, and together could exceed it. See §8 S1.

### 3.4 Tax-free cash with drawdown (PCLS) †
- **Limit.** The PCLS may not exceed the **permitted maximum**, which is the lowest of: the **applicable amount**; the available LSA; the available LSDBA [S48]. An enhanced LSDBA is ignored for this purpose [S48].
- **Applicable amount for drawdown:** one-third of the amount designated to drawdown, less any part attributable to a disqualifying pension credit (a pension-sharing credit from a pension already in payment) [S49, Sch.29 para 2A; S48]. Pension credits are not modelled (listed, §9 Q34), so the model uses one-third. Equivalently 25% of designated amount plus lump sum. HMRC example: £400,000 pot, £300,000 designated, PCLS £100,000 [S49 example 1].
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

**Model at 1.0.** `access`: `Open` from NMPA. `characterise(ctx, acct, gross)`: the account's access method decides the split (UFPLS or drawdown, a `PackData` decision on the scenario or the account). Returns `IncomeParts` with `PensionTaxFree` and `PensionTaxable` and effects: allowance use, `crystallised` share, and `mpaa_triggered = Some(month)` if not already set. The fixed-point solver calls `characterise` repeatedly; only settled effects apply (R3), which suits this. `targets()`: "tax-free amount only" (drawdown: the remaining PCLS; UFPLS: no withdrawal is only tax-free, so this target is not offered for a UFPLS account, §8 S7). Pack state: per account (`crystallised` share, access method), per person (`lsa_used`, `lsdba_used`, `mpaa_triggered`). What the plan assumes when the access method isn't entered: §23.2.

### 3.6 Annuity purchase from a DC pot (§7.11) †
- **What can buy one.** A lifetime annuity can only be bought from a money purchase arrangement: with uncrystallised funds, a drawdown fund or a flexi-access drawdown fund [S53].
- **Tax-free share.** When bought from uncrystallised funds, a PCLS of up to one-third of the annuity purchase price can be paid, within the permitted maximum (§3.4) [S53; S49 para 2B]. None arises from funds already in drawdown [S53; S47]. So for an amount *A* taken from *U* with `tax_free_first`: *T* = min(*A*/4, available LSA, available LSDBA); premium = *A* − *T*. (The one-third of the premium and one-quarter of *A* agree when uncapped: *T* = (*A* − *T*)/3.) From *C*: *T* = 0, premium = *A*.
- **Income.** Taxed as pension income under PAYE [S53].
- **Guarantee.** Since 6 April 2015 a guarantee period can be of any length [S53].
- **MPAA: does buying an annuity trigger it?** A lifetime annuity that **cannot decrease** except in prescribed circumstances does **not** trigger the MPAA [S56 item 5]. One whose contract lets the income decrease does trigger it, immediately before the first annuity payment [S55 item 6]. Since 2015 a lifetime annuity may decrease in any circumstances its contract sets out [S53]. So a level or fixed-escalation annuity does not trigger. For an **inflation-linked** annuity the statute decides (Verifier finding D4, #175; corrects §9 Q10):
  - Buying a lifetime annuity within Sch 28 para 3(1A) is a flexible access when its contract lets its amount go down in ways other than those that regulations under para 3(1)(d) allow [S133 s.227G(7)–(8); Sch 28 para 3(1)(d), (1A)].
  - Those regulations allow the amount to vary year to year in line with the retail prices index (or the value of freely marketable assets, or an index of them), or by a percentage no larger than that change [S131 reg 2(2)(a)]. That limit is read as bounding the size of a fall: a fall larger than RPI's, including any fall (such as one with CPI) in a year when RPI rises, is beyond what reg 2 allows. The consumer prices index is not named. SI 2011/1751 reg 10 amends only reg 2(4), the investment-linked conditions, so it changes nothing here [S132].
  - So an annuity linked to RPI, or one that never falls (a floor of 0%), does **not** trigger the MPAA. One whose payments could fall by more than RPI allows, such as one linked to CPI with no floor, **does**. One linked to CPI whose falls are capped within RPI's does not.

Appendix C's expectation is confirmed for a standard (level) lifetime annuity.

**Model at 1.0.** `annuity_purchase(ctx, from, annuity, when, amount, tax_free_first) -> AnnuityFunding { premium, tax_free_cash, income_character: Annuity, effects }`, where `annuity` is the event being priced and `when` the month it is bought. The effects are `lsa_used`, `lsdba_used`, `crystallised` share, and `mpaa_triggered` only if this annuity (its `escalation`) can fall by more than reg 2 allows. The trigger is immediately before the first payment [S55 item 6], which the core makes the month after `when` (docs/07 §7.11 step 3), so the MPAA applies from that month's tax year. In that year inputs are spread evenly over their months, and those in the trigger month and every later month count. The trigger falls inside that month, immediately before the payment, so the month's later inputs are after it; counting the whole month is the reading that can only lower the allowance, never raise it. A withdrawal's trigger month counts the same way (§3.7, §15.3; Orchestrator decision on #348). A level annuity or a fixed rate of 0 or more never triggers it; a negative fixed rate falls whatever prices do and does. `escalation: Inflation` carries no index, so the pension account it is bought from holds the fact as a scenario decision, `annuity_fall`: `never` (a 0% floor) and `within_rpi` (linked to RPI, or falling no more than it) do not trigger; `beyond_rpi` (such as CPI with no floor) does. **Default:** with `annuity_fall` not entered, a price-linked annuity is taken to trigger the MPAA, and the run says so for the account (`uk.annuity_fall_not_entered`; AGENTS.md rule 15). Two reasons: the projection moves the income with the scenario's price index with no floor, which is the case that triggers; and assuming the trigger can only lower the allowance the plan relies on, never raise it. The fact is per account, not per annuity, because the event has no pack data (a core type, R22); every price-linked annuity from one account shares it. `annuity_sources()`: `uk.dc_workplace`, `uk.sipp`. The annuity stream is taxed through `characterise` as NSND (`Character::Annuity`). Pack state: as §3.5. Purchase from both *U* and *C* in one event splits *A* by the account's crystallised share.

*Note (#129):* before #129 the hook wasn't told which annuity it priced, so an account funding an annuity that could fall made every purchase from it trigger the MPAA (`uk.annuity_mpaa_assumed`), from the drawdown rule's month. That approximation is gone: each purchase is judged on its own escalation and timed from its own first payment.

### 3.7 The money purchase annual allowance (MPAA) and what triggers it †
- **Amount.** £10,000 from 2023-24 [S54]; £10,000 for 2026/27 and 2027/28 [S33]. No unused MPAA can be carried forward [S54].
- **Triggers** (the earliest is when the person "first flexibly accesses") [S55]: the first payment from a newly designated flexi-access drawdown fund; the first UFPLS; the first payment of a lifetime annuity that can decrease; and others not modelled (pre-2015 drawdown conversions, stand-alone lump sums with primary protection, scheme pensions from schemes with fewer than 12 pensioners, overseas schemes).
- **Not triggers** [S56]: a PCLS; a trivial commutation or small-pot lump sum; a lifetime annuity that cannot decrease; a scheme pension from a scheme with at least 11 other pensioners; capped drawdown within the cap; payments from a **beneficiary's** flexi-access drawdown fund.
- **How it applies.** It applies from the tax year of the first flexible access and in **every later year** [S54]. In the trigger year only money purchase inputs **after** the trigger count against it [S54]. The charge is worked out two ways (the "alternative" with the MPAA, and the "default" with the full annual allowance) and the higher chargeable amount applies [S54]. The annual allowance, its taper and the full test are in §15.
- **The trigger is per person, across all schemes** (it is a status of the individual) [S54; S55].

**Model at 1.0.** Set by effects from `characterise` (§3.5) and `annuity_purchase` (§3.6): `mpaa_triggered: Option<YearMonth>` in person state, seeded from `UkPersonFacts::mpaa_triggered` (docs/07 §5.6). Read by `contribute`, which compares the year's money purchase contributions (employee + employer, gross) with £10,000 and raises a warning above it (Appendix E case 2; the full annual-allowance test is §15.3). **⚠ Seam:** in the pipeline `contribute` (step 2) runs before settle (step 9), so in the trigger period the contributions are checked before the trigger is known. And contributions are a yearly amount with no month, so the pack can't count only the part after the trigger month. The pack can raise the warning only from the next period, or approximate the trigger year by apportioning the contributions by months. §8 S3. In the trigger year the pack spreads each input evenly over the months it accrues in and counts the trigger month and every later month, for a drawdown withdrawal or UFPLS and for an annuity's first payment alike. The trigger month counts because the trigger falls inside it, so the month's later inputs are after the trigger, and counting all of it can only lower the allowance (Orchestrator decision on #348).

---

## 4. Taxable withdrawals and the bands
- Taxable pension withdrawals (drawdown income, the taxable part of UFPLS, annuity income, any excess over the allowances) are NSND income of the member (`PensionTaxable` or `Annuity`) and sit at the top of NSND, below savings and dividends (§2.8). For a Scottish taxpayer they use the Scottish bands (§2.7) [S3; S26: Scottish rates apply to "wages, pension and most other taxable income"].
- Tax-free parts (`PensionTaxFree`) are not income.

**Model at 1.0.** `characterise` returns the parts; `tax` taxes them. `targets()` (Appendix C): personal allowance; top of the basic-rate band (rUK: PA + BRL; Scottish: which "basic" band the user means is ambiguous, because the Scottish basic band ends at £16,956 while the UK basic rate limit, which governs savings, is £37,700 — the pack should offer both by name); top of the higher-rate band; taper start (ANI £100,000); tax-free amount only (§3.5). Each target is per person (docs/07 §7.4). Appendix E case 7 (a couple filling bands) is expressible: one person's PA filled from their own pension while the other's earnings use theirs.

---

## 5. Contributions: relief at source and net pay

### 5.1 Which method applies
The method is fixed by the scheme, not chosen by the member [S58]. Net pay is described for contributions to an employer's occupational scheme [S58]. Relief at source (RAS) is described for contributions paid net of the relevant rate [S57; S58]. [S57] says a registered scheme must operate relief at source unless its rules allow net pay or gross contributions, that an employer's scheme may choose net pay for all its employee members, and that a retirement annuity provider may decline relief at source; it does not say which schemes in practice use which, so the spec makes no claim about that: the method is a per-account fact the user enters (`ReliefMethod`, docs/07 §5.6). What the plan assumes when it isn't entered, and which method is cautious: §23.1.

### 5.2 Relief at source, and extending the bands
- **At source.** The member pays the contribution net of "the relevant rate", and the scheme claims that tax from HMRC and adds it to the pot [S57; S59 s.192(1)–(3)]. The relevant rate is the Scottish basic rate for a Scottish taxpayer, the Welsh basic rate for a Welsh taxpayer, and the basic rate otherwise [S59 s.192(1A); S57]. All are 20% for 2026/27 (§2.6, §2.7). So a gross contribution *g* costs the member 0.8*g*; HMRC example £100 gross, £80 paid [S57].
- **Starter-rate Scottish taxpayers and non-taxpayers** still get relief at the Scottish basic rate; HMRC does not recover the difference between the starter and basic rates [S57].
- **Low earners.** A member may get relief on contributions up to the higher of their relevant UK earnings and the basic amount of £3,600; where earnings are below £3,600, relief at source is the only way to get relief on the excess up to £3,600 [S57; S58]. Whether the £3,600 is gross: see §15.1.
- **Higher and additional rate relief: extending the limits.** If, apart from this rule, any of the person's income would be charged at the higher or additional rate, then, on a claim, the basic rate limit and the higher rate limit for the year are each increased by the contribution [S59 s.192(4)]. For a Scottish taxpayer with income at a Scottish rate above the Scottish basic rate, the Scottish basic rate limit and every Scottish rate limit above it are each increased instead [S59 s.192(4A)]. For a Welsh taxpayer the rUK limits are increased [S59 s.192(4B)]. The statute's words are that the limits "are increased by the amount of the contribution" [S59 s.192(4), (4A), (4B)].¹ The contribution here is the **gross** amount: s.192(2) treats the member as having paid the tax deducted [S59], and HMRC's examples give the extra relief as the rate difference on the gross [S57, £1,000 example]. The model assumes the claim is made.
- **Effect.** A Scottish intermediate-rate taxpayer gets the extra 1% through the extension of the Scottish basic limit [S59 s.192(4A); S57 on claiming via Self Assessment].
- **Adjusted net income** is reduced by *g* (§2.5) [S14 s.58 Step 3].

¹ Contains public sector information licensed under the Open Government Licence v3.0. Source: Finance Act 2004 s.192, legislation.gov.uk.

**Model at 1.0.** `contribute` returns a `ContributionResult` crediting *g* to the pot, costing the member 0.8*g*, and an effect `ras_gross[person][year] += g`. `tax` reads it from pack state to extend the limits and reduce ANI (Appendix E case 4). **Dependency at the seam:** this works only if the effects of `contribute` are applied before `tax` is called in the same period. docs/07 §6.1 says effects are applied "in pipeline order", which puts step 2 before step 9, but the seam PR should state it. Pack state also needs per-tax-year accumulators with no "start of year" hook to reset them; keying them by tax year from `PeriodCtx` avoids that (§8 S5). For Scottish taxpayers **decided (§9 Q5):** the UK limits (which govern their savings, dividends and gains) are extended too. The reading is not settled, so in each period where the other reading would change the household's tax (income tax and capital gains tax, any Marriage Allowance included) by half a penny or more, a run warns `uk.scottish_relief_extension_unsettled` on each Scottish taxpayer who paid in at source. The change can come from their savings or dividend tax, their savings allowance, their capital gains tax, or a Marriage Allowance the UK limits decide. A change in the savings allowance that the tax does not show, such as an allowance that covers the interest either way, raises nothing. Its data give the gross contribution; the person's tax for the period with and without the UK extension, and the difference; their savings allowance both ways; and the household's tax both ways, and the difference.

### 5.3 Net pay
- The employer deducts the contribution from gross pay **before** income tax is worked out, so the member gets relief at their marginal rate with no claim [S58].
- Relief under net pay is at the member's marginal rate [S58], which is 0% for someone whose taxable income is below the personal allowance; a 2022 policy paper says such savers get no relief, while relief at source still adds 20% for non-taxpayers [S70]. HMRC's Low Earner's Pension Payment, from 2024-25, pays people in net pay schemes who did not benefit from relief [S60]. The 2022 paper describes the top-up as equal to the relief not already received at the relevant (basic) rate [S70]; the current page gives no amount [S60]. It is **not modelled** at 1.0 (decided, §9 Q17; listed in §10).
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
- **The two-year rule.** Until now, the tax-free treatment of a death under 75 also required the lump sum to be paid, or the funds designated, within two years of the scheme first knowing (or reasonably being expected to know) of the death [S63; S65]. HMRC's manual (updated 30 November 2026) now says there is no two-year period for payments on or after **28 October 2026** [S63; S64; S65], while for beneficiary's drawdown it says the two-year rule still applies to designations made before that date [S65], and [S32 measure 1.18] describes this as a Budget 2026 measure to be legislated in Finance Bill 2026-27. gov.uk's citizen page still describes the two-year rule [S61]. The model has no payment delay, so the rule does not change the model's result either way; the conflict is recorded as §9 Q8. **Decided (§9 Q8):** follow HMRC's manual: the rule ends for payments from 28 October 2026. No numbers change.
- **Proposed:** Budget 2026 also proposes a new process for taxing lump sum death benefits above the LSDBA, charged on the beneficiary at their marginal rate for the year of payment rather than as their pension income, retrospective to 6 April 2024 [S32 measure 1.17]. Not law, and not modelled; listed in §20 (§9 Q9).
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
- **Pensions: ⚠ conflict in docs/07.** Appendix E case 6 says `on_death` "passes on the pension". But §5.9 and §15.3 say inherited pensions "are not modelled", and §19 q17 confirms that. Expressing the rule above would need `SurvivorChanges` to create a **new account** of a new kind (a beneficiary's drawdown fund) with its own pack data: whether withdrawals are tax-free (death under 75) or taxable (75 or over), and that it never triggers the MPAA. Whether "inherited wrappers" in `SurvivorChanges` can do that is not stated in §6.1. The lead decided on 2026-12-02 to model it, and C5 in `docs/seam-walkthrough.md` lets `SurvivorChanges` retitle the pension to that kind (§9 Q15).
- The survivor's tax "changes from the next period" (Appendix E case 6) fits: the deceased's own allowance and bands are theirs for the whole tax year of death; part 1 found no rule that moves them to the survivor.

---

## 11. State Pension

### 11.1 The new State Pension: amount
- **Who it is for.** The new State Pension (Pensions Act 2014 Part 1) is for people who reach State Pension age on or after 6 April 2016 [S81]. People who reached it earlier are in §11.6.
- **Full rate.** £241.30 a week in 2026/27 [S71; S81; S72]. **£250.70 a week in 2027/28** [S72], which DWP publishes as "proposed" rates [S72]; GAD says the Secretary of State formally confirmed the 2027-28 increase on 28 October 2026, a rise of 3.9% to £13,036.40 a year [S73]. £250.70 × 52 = £13,036.40, so the two agree. The rate is set by an up-rating order, and none was found for 2027-28. **Decided (§9 Q20):** the 2027/28 rate goes in only once the up-rating order is made.
- **Yearly amount.** The model uses weekly rate × 52. gov.uk's own example of 52 weeks of arrears gives £12,547.60 = £241.30 × 52 [S80].
- **Qualifying years** (records starting on or after 6 April 2016) [S76; S79 reg 13]:
  - fewer than **10** qualifying years: no new State Pension [S79 reg 13, for both s.2(3) and s.4(2)];
  - *N* qualifying years, 10 ≤ *N* < 35: the reduced rate, **(*N*/35) × full rate** [S76 s.3(2), formula read from the XML of the page: 1/35 × N × full rate];
  - 35 or more: the full rate [S81].
  - Example (Verifier): 20 qualifying years in 2026/27 gives 20/35 × £241.30 = £137.8857… a week. Whether the weekly amount is rounded, and how, was not read; the model does not round (P8).
- **People with National Insurance records before 6 April 2016** get a **starting amount**, the higher of the old-rules amount and the new-rules amount at 5 April 2016, each with a deduction for any contracting out [S81; S77 is the transitional rate in law]. If it is above the full rate the excess is a **protected payment**, paid on top and uprated each year by CPI [S71; S72 shows the protected payment uprated 3.80% for 2026-27 and 3.50% for 2027-28]. If it is below, each further qualifying year after 5 April 2016 adds 1/35 of the full rate until the full rate or State Pension age is reached [S81]. **Source discrepancy (immaterial):** [S81] values one year at about £6.89 a week and says that is £230.25 divided by 35. It isn't: £230.25 / 35 = £6.58, while £241.30 / 35 = £6.89. The figure is right for 2026/27 and the divisor named (the 2025/26 rate) is wrong. The starting amount cannot be computed from anything the model holds; the user enters it (§11.5).
- **Taxable.** The State Pension is pension income within ITEPA 2003 Part 9 [S85 s.577, which includes pensions under Pensions Act 2014 Part 1] and taxable [S86]. How tax on it is collected was not read; it doesn't change the amount.

**Model at 1.0.** An `EntitlementSpec` `uk.state_pension`. Facts on the entitlement: either the **forecast weekly amount at State Pension age** (in today's money, as DWP's forecast gives it), or **qualifying years** to date plus expected further years (the pack applies *N*/35), plus an optional **protected payment**. Decisions on the scenario: the claim date (§11.3) and the uprating assumption (§11.4). `entitlement_streams` yields a `Character::StatePension` stream from the claim date. Pack state: none.

### 11.2 State Pension age †
The law sets pensionable age by date of birth [S74 Sch.4 para 1, as amended by S75]. For a person born on date *d*:

| Born | Pensionable age |
|---|---|
| 6 October 1954 – 5 April 1960 | the 66th birthday [S74 para 1(6)] |
| 6 April 1960 – 5 March 1961 | 66 years and *m* months, where *m* = 1 for births 6 April – 5 May 1960, rising by one month for each later band running from the 6th of one month to the 5th of the next, to *m* = 11 for 6 February – 5 March 1961 [S74 para 1(7), Table 3; S75] |
| 6 March 1961 – 5 April 1977 | the 67th birthday [S74 para 1(8)] |
| 6 April 1977 – 5 April 1978 | a fixed date by band [S74 para 1(9), Table 4]: 6 Apr–5 May 1977 → 6 May 2044; 6 May–5 Jun → 6 Jul 2044; 6 Jun–5 Jul → 6 Sep 2044; 6 Jul–5 Aug → 6 Nov 2044; 6 Aug–5 Sep → 6 Jan 2045; 6 Sep–5 Oct → 6 Mar 2045; 6 Oct–5 Nov → 6 May 2045; 6 Nov–5 Dec 1977 → 6 Jul 2045; 6 Dec 1977–5 Jan 1978 → 6 Sep 2045; 6 Jan–5 Feb 1978 → 6 Nov 2045; 6 Feb–5 Mar 1978 → 6 Jan 2046; 6 Mar–5 Apr 1978 → 6 Mar 2046 |
| 6 April 1978 or later | the 68th birthday [S74 para 1(10)] |

- **Days that don't exist.** For the 66-and-months band, three dates of birth would land on a day the month lacks. The statute fixes them: born 31 July 1960 → 30 November 2026; born 31 December 1960 → 30 September 2027; born 31 January 1961 → 30 November 2027 [S74 para 1(7A); S75]. No other date in that band lands on a missing day (checked by the spec author by working through each band; the Verifier should repeat it).
- **Born before 6 October 1954.** Everyone born then reached pensionable age before 2020, so the pack only needs to know that they have reached it. The earlier rules were not read.
- **The rises to 67 and 68 are law**, not estimates; they are dated, so they are part of the table above rather than `ScheduledChange` values (§20).
- **Review in progress, not law.** The third State Pension age review under the Pensions Act 2014 started in July 2025. The DWP collection lists only its terms of reference and a call for evidence; the call ran from 18 August to 24 October 2025 [S126]; no outcome was published by 2026-12-02 [S84]. Any change would be a future law. Not a scheduled change (confirmed, §9 Q21).
- **Northern Ireland.** S74 extends to Great Britain. Northern Ireland has its own legislation, which was not read. The spec assumes the same timetable for `nir` (confirmed, §9 Q21).
- **Births on 29 February** and the general rule for when a person "attains" an age were not read (§9 Q11 covers the month convention).

**Model at 1.0.** `milestones()` emits `uk.state_pension_age` for each person, with the day-level date in its label (§18). The stream in §11.1 starts at the claim date, which is State Pension age unless deferred. The pack test (docs/07 §6.1) compares the milestone with the first period of the stream for an undeferred claim.

### 11.3 Deferral
- **Increment.** For each whole week of deferral, an increment of **1/9 of 1%** [S79 reg 10] of the weekly rate the person would otherwise have received; **that rate includes the protected payment**: s.17(4) takes the rate "immediately before the end of that period" [S78], which for a person with pre-2016 years is the transitional rate, the full rate plus the excess, that is the protected payment [S130 s.5(1), Sch 2 para 4(4)]; no provision excludes the excess, and SI 2015/173 regs 12A, 22 and 23 only change which rate the percentage is taken of [S79]. The rate is each part as it stands at the end of the deferral: the full rate uprated by the user's assumption (§11.4), and the protected payment uprated by prices [S130 Sch 2 para 4(3); S72]. The pack raises the protected payment by prices even when the user's assumption leaves the full rate un-uprated. **Worked example** (the Verifier's D2, #173): a full rate of £241.30 and a £20 protected payment, deferred 52 weeks, with no uprating and no price growth. The yearly total is £261.30 × 52 × (1 + 52/900) = £14,372.66, of which the increments are £785.06. With price growth, the protected payment in the increment is £20 grown to the claim. One increment is given per whole week, at the percentage specified in regulations [S78 s.17(3)–(5)]. No increase is given if it would be less than 1% of the weekly rate [S78 s.17(2)], so deferral of fewer than 9 weeks gives nothing [S80]. So *w* whole weeks give *w*/900 of the weekly rate. The increments are uprated by the up-rating order [S78 s.17(6)]; DWP shows them uprated at 3.80% for 2026-27 and 3.50% for 2027-28, the same as the protected payment [S72], and gov.uk says the extra usually rises with CPI [S80].
- **Source discrepancy †.** [S80] says 52 weeks gives a little under 5.8% and an extra £13.99 a week on £241.30. The statute gives 52/900 = 5.777…%, which is £13.94. 104 weeks: [S80] says £27.99 (11.6%); the statute gives 104/900 × £241.30 = £27.88. gov.uk appears to round the rate to 5.8% a year before multiplying. The model follows the statute (decided, §9 Q22).
- **Arrears instead of an increase.** [S80] says a person can take up to 52 weeks of arrears as a one-off payment, with no interest, instead of the increase for those weeks. The claims rules behind this were not read. Not modelled: a deferral in the model always gives the increase.
- **Weeks from months.** The model has months, and deferral is counted in whole weeks from a day-level State Pension age. **Decided (§9 Q22):** whole weeks from the State Pension age date to the first day of the claim month.
- **No deferral credit while on certain benefits** [S81]; not modelled.

**Model at 1.0.** Scenario decision: claim date (`EntitlementPolicy`). `entitlement_streams` yields the base stream from the claim date with the §11.4 uprating assumption, plus a second stream for the increment that is uprated by prices (CPI), since the base and the increment are uprated differently [S72; S80].

### 11.4 Uprating, and the triple lock as an assumption
- **The law.** Each year the Secretary of State must review the full rate of the new State Pension (and the basic pension) against the general level of earnings, and if earnings have risen, must propose an increase of **at least** that percentage [S83 s.150A]. Neither prices nor 2.5% appears in the section [S83]. So the only floor in law is earnings growth.
- **The triple lock is policy**, not law. Budget 2026 confirmed an "Adjusted State Pension Triple Lock" from April 2030: a rise each year by the highest of 2.5%, inflation, or the increase that keeps the State Pension at the ratio to earnings reached in April 2029 [S73]. [S73] does not say it is, or will be, legislated. **Not a scheduled change**, and not offered at 1.0 (§9 Q23).
- **Protected payments and increments** rise with prices [S71; S72; S80].

**Model at 1.0.** A scenario assumption with choices: with prices (CPI), the default, shown as "With inflation" and stored as `prices`; or a fixed rate. **Decided (§9 Q23):** there is no higher-of ("triple lock") option at 1.0, because earnings are not modelled and `GrowthRule` can't write "the higher of inflation and 2.5%" on a Monte Carlo price path (§8 S9). So this stream needs no S9 seam change. The triple lock and the Adjusted Triple Lock are not law and are listed in §10. What the plan assumes when the uprating isn't entered, and why it is cautious: §23.3.

### 11.5 What the user enters
- Where: on Income, in "Add or change a pension income", as it pays a yearly amount (docs/07 §11.2, #570, #573).
- The DWP forecast (weekly, today's money) is the simplest fact to enter. What DWP's forecast assumes about future years was not read, so the form says that the pack takes the figure as the amount at State Pension age in today's money, uprated from today by the scenario's assumption.
- Or qualifying years, for someone with no record before 6 April 2016 (§11.1).

### 11.6 People who reached State Pension age before 6 April 2016
They have the old State Pension (basic pension £184.90 a week in 2026/27 and £192.10 in 2027/28, proposed [S72], so the 2027/28 figure waits for the up-rating order, §9 Q20) and any additional pension. The model takes the **amount in payment**, entered by the user, with its own uprating assumption, and models nothing more (Appendix C). Additional pension is uprated by the percentages in the up-rating order, 3.80% for 2026-27 and 3.50% for 2027-28 [S72], the same as the protected payment, which [S71] says rises with CPI.

### 11.7 On death
- **The new State Pension is the person's own** and is not passed on [S82: based on the person's own National Insurance record]. It stops at death.
- **Exceptions, not modelled at 1.0** [S82]: a surviving spouse or civil partner may inherit part of an additional State Pension, **half of a protected payment**, and extra State Pension or a lump sum from deferral, each under conditions about when the marriage began (before 6 April 2016, for the additional pension and the protected payment) and when the deceased reached State Pension age or died (for the deferral extra, the couple must have been married at death and the deceased must have reached State Pension age before 6 April 2016); remarriage before State Pension age ends it. Also a married woman's reduced-rate election, which can let her use her partner's record.

**Model at 1.0.** The stream has no survivor percentage (`survivor_percentage = 0`). The exceptions are on the limitations list (§10).

### 11.8 Proposed: the Pension Tax Allowance
Part 1 §2.10. If Finance Bill 2026-27 enacts it, it needs to know whether the person has reached State Pension age by the end of the tax year, which §11.2 gives.

---

## 12. Defined benefit schemes

A DB pension is a promise whose amount the **scheme rules** set. The law sets only a few minimum terms and the tax treatment. So most of a DB entitlement is user input, and the pack applies the law around it.

### 12.1 What the scheme sets (user input)
Where: on Income, in "Add or change a pension income", as it pays a yearly amount; a defined contribution pot, which has a balance, is an account on Assets and debts (docs/07 §11.2, #570, #573).

Accrued pension (or a forecast at normal pension age); normal pension age; the accrual basis (final salary or career-average (CARE)), with the accrual rate and pay for active members; revaluation in deferment and indexation in payment where they beat the statutory minimum; early and late retirement factors; the commutation factor and any automatic lump sum; the spouse's or dependant's pension fraction; any bridging pension. None of these is in statute, so none has a citation; they are labelled as the user's.

### 12.2 Revaluation before payment (statutory minimum)
- Each year the Secretary of State makes an order giving a **higher** and a **lower** revaluation percentage for each revaluation period [S90 Sch.3 para 2(1)]. Each is the lesser of the rise in prices over the reference period and a cap: **5% a year compound** for the higher, **2.5% a year compound** for the lower [S90 para 2(3), (3A), (6)]. The member's percentage is the one in the order made in the last calendar year before they reach normal pension age, for the number of complete years in their deferment [S90 para 2(7)].
- **2026 order** [S91]: for the revaluation period 1 January – 31 December 2026 (members reaching normal pension age in 2027), higher 3.5% and lower 2.5% [S91 art. 2; S165 paras 5.11, 6.1, 6.3]. Each order sets percentages for each revaluation period length; there is no lower percentage for periods starting before 1 January 2009.
- Which accrual takes the lower cap (the 2009 amendment that introduced it [S90 amendment note]) and how the percentages are applied under Schedule 3 para 1 were not read (§9 Q24). **Decided (§9 Q24):** no "statutory minimum" choice at 1.0; the user enters the revaluation and indexation rates; listed in §10.

**Model at 1.0.** A deferred DB entitlement grows from the observation date to its start at a rate the user enters: a fixed rate, or prices (shown as "With inflation", stored as `prices`). There is no "statutory minimum" option at 1.0 (§9 Q24); the rules above are context. An active member's future accrual is the scheme's rule and is entered as a forecast. What the plan assumes when the revaluation isn't entered: §23.4.

### 12.3 Indexation in payment (statutory minimum, "LPI") †
- A registered occupational scheme that is not a public service scheme must increase a pension in payment each year, for the part attributable to service on or after **6 April 1997**, by at least "the appropriate percentage" [S89 s.51(2)], which is defined in s.54 (not read, §9 Q24). A scheme whose rules already give at least the lower of CPI over the reference period and a default percentage is exempt [S89 s.51(3)–(4)]. The default percentages are **5% a year** for a "category X" pension (in payment before the commencement day, or wholly from service before it) and **2.5% a year** for a "category Y" pension (in payment from that day and wholly from service on or after it); a pension from both is treated as two [S89 s.51(4A)–(4C), (4ZF)]. "Commencement day" is not defined in the text read; the amendment notes put the change into force on 6 April 2005 (§9 Q24). An RPI-linked rule can satisfy it [S89 s.51(4ZA)–(4ZD)].
- Not required for service before 6 April 1997 (outside s.51(1)), for money purchase benefits in the cases s.51(1)(a)(iii) sets out, for cash balance benefits in the cases in s.51(7)–(8), for voluntary contributions, or for pension credits [S89 s.51(1), (6), (7)]; schemes often pay more by their rules.
- **Public service schemes** are outside s.51; their increases follow other legislation, which was not read. The user chooses the rule.

**Model at 1.0.** `DefinedBenefit` stream with a growth rule from the scenario: fixed, prices (shown as "With inflation", stored as `prices`) or none, at the rate the user enters. There is no "statutory minimum" option at 1.0 (§9 Q24). What the plan assumes when the indexation isn't entered: §23.4.

### 12.4 Tax-free lump sum from a DB scheme (commutation) †
- A DB lump sum taken when the pension starts is a PCLS, within the same permitted maximum as §3.4: the lowest of the **applicable amount**, the available LSA and the available LSDBA [S48; S49].
- **Applicable amount for a DB arrangement** [S49, FA 2004 Sch.29 para 2C]: (*A* + 20 × *C* − *D*) / 4, where *A* is the lump sum, *C* the pension payable in the first 12 months, 20 the valuation factor, and *D* a deduction for disqualifying pension credits (not modelled, so *D* = 0). HMRC example: £40,000 lump sum and £10,000 pension give (£40,000 + £200,000)/4 = £60,000, so a lump sum of £40,000 is within it [S49 example 4].
- **Commutation.** Where the lump sum is bought by giving up pension at a commutation factor *f* (£ of lump sum per £1 a year of pension given up) from a pre-commutation pension *g*, the largest PCLS is **20*fg* / (20 + 3*f*)** [S49]. HMRC example: *f* = 15, *g* = £30,000 gives £138,461 [S49 example 7]. (The spec author derived the same expression from the applicable amount with *C* = *g* − *A*/*f*; the Verifier should repeat it.)
- **Bridging pension.** *C* is the pension payable in the 12 months from the day of entitlement, "assuming that it remains payable throughout that period at the rate at which it is payable on that day" [FA 2004 Sch.29 para 2C(2)], and it is "the actual post-commutation pension" [S49]. A bridging pension is part of the scheme pension though it reduces at State Pension age [S88], so one **payable from the day of entitlement** is in *C*, and with *b* a year of bridging not commuted the largest PCLS is **20*f*(*g* + *b*) / (20 + 3*f*)**. It counts at its full rate even if it stops within those 12 months, by para 2C(2)'s assumption. Verifier example (D6, #242): *f* = 15, *g* = £30,000, *b* = £8,000 give 300 × £38,000 / 65 = £175,384.62. A bridging pension that starts **later** is not payable at the rate on that day and is **not** in *C*. The allowance cap below still applies. **Model rule:** the pack commutes only the main pension, so it never offers more than *fg*; the law's limit is the formula above (§9 Q36).
- **Allowance cap.** If the available LSA is lower, the lump sum above it is not a PCLS [S49 example 8: £105,000 lump sum and £15,000 pension give an applicable amount of £101,250, the available allowance was £100,000, and £3,750 was not a PCLS]. The model never commutes beyond the permitted maximum. **Decided (§9 Q32):** the cap stays at the permitted maximum. HMRC's figure of £3,750 not a PCLS is the excess over the applicable amount (£101,250); the available allowance caps the PCLS at £100,000, which would leave £5,000.
- Uses the LSA and LSDBA like any other relevant lump sum (§3.3). Does **not** trigger the MPAA: a scheme pension from a scheme with at least 11 other pensioners doesn't, and a PCLS doesn't [S56].
- **Access age.** A DB pension can't be paid before NMPA (55, 57 from 6 April 2028), except on ill health or with a protected pension age (§3.1) [S37]. The 2028 rise applies to DB schemes too [S36 s.279(1)(a)].

**Model at 1.0.** Scenario decision on the entitlement: no lump sum, a chosen lump sum, or the maximum, with the scheme's factor *f*. `entitlement_streams` returns the reduced pension stream, a one-time `PensionTaxFree` lump sum, and effects `lsa_used += T`, `lsdba_used += T`. **⚠ Seam:** `entitlement_streams` takes no `PeriodCtx` and no state, so it can't see how much LSA earlier DC withdrawals on this path have used, and DC withdrawals vary by Monte Carlo path (§8 S10).

### 12.5 Bridging pensions
- A scheme may pay a higher pension before State Pension age and reduce it at that age. HMRC allows the reduction for members reaching State Pension age on or after 6 April 2016 if it takes effect between the member's 60th birthday and the later of their 65th birthday and State Pension age, and if the total reductions in that period do not exceed **200% of the full rate of the State Pension** at the time (Pensions Act 2014 s.3(1)) [S88]. At 2026/27 rates that is 2 × £241.30 = £482.60 a week. HMRC example: the full rate of the State Pension is £8,500 a year, so the limit is £17,000, and a reduction of £10,000 is allowed [S88]. Otherwise a scheme pension must be paid for life at no less than its initial rate, apart from listed cases [S88].

**Model at 1.0.** Two `DefinedBenefit` streams from the same entitlement: the bridging part ends at the `uk.state_pension_age` milestone (docs/07 Appendix E case 19). The pack **validates** that the step-down falls in the permitted window and does not exceed 200% of the full rate (annualised at weekly × 52) and raises an `Issue` otherwise.

### 12.6 Tax and death
- DB pensions, including a dependant's scheme pension, are taxable pension income at any age of death [S61]. `Character::DefinedBenefit`, NSND (§2.4).
- Spouse's or dependant's pension: the scheme's fraction, as the stream's `survivor_percentage`.
- DB transfers out are not modelled (docs/07 §15.3).

### 12.7 Proposed: DB surplus paid to members
Budget 2026 proposes letting schemes pay surplus to members from 6 April 2027, taxed as pension income [S32 measure 1.19]. Not law; not modelled.

---

## 13. ISAs and the Lifetime ISA

### 13.1 The annual subscription limit
- **£20,000** per person in 2026/27 [S66; S33] and **£20,000 in 2027/28** [S33]. It covers all of a person's ISAs together; Lifetime ISA subscriptions count towards it [S92].
- 18 or over to open an ISA [S66]. Junior ISAs (£9,000 [S33]) belong to dependants and are not modelled (docs/07 §5.8).
- **Tax.** Interest, dividends and gains inside an ISA are free of income tax and capital gains tax, and withdrawals are not income [S66 overview: saving in an ISA is tax-free]. The statutory basis (the ISA Regulations 1998 and the income tax and CGT exemptions) was not read; the lead confirmed the treatment (§9 Q35). The pack's `characterise_growth` returns `TaxFree`; `characterise` returns `TaxFree`.
- **Flexible ISAs** (money withdrawn and replaced in the same year without using the limit) are not modelled.
- **Property sale proceeds into an ISA, Lifetime ISA or pension.** A `SellProperty` event places its proceeds in the account it names without going through `contribute`, so proceeds sent to an ISA or Lifetime ISA would skip the limits above and the Lifetime ISA's own limit and bonus rules (§13.3), and proceeds sent to a pension would skip the annual allowance and the MPAA (§15) and later come out 25% tax-free. **Model at 1.0** (Orchestrator rulings on #77, #130 and #131): core validation, for every pack, refuses any account whose role is not cash or taxable, raising the Issue `income_account_role` at `events[i].effects[j].proceeds_to` for each such event. The user sells into cash and contributes from there, within the limits (§14.3).

### 13.2 The Cash ISA limit from April 2027 †
- **Made and then revoked.** SI 2026/1018, made 10 September 2026 and in force on 6 April 2027, would have limited cash ISA subscriptions to **£12,000** a year for anyone aged 64 or under at the end of the tax year, and stopped such people transferring stocks and shares ISA money into cash [S96]. SI 2026/1218, made 18 November 2026, **revokes** SI 2026/1018 (reg 12), and comes into force on the same day, 6 April 2027 [S97]. HMRC says the £20,000 cash limit is kept from 6 April 2027 and the reduction and its anti-circumvention rules will not take effect [S98]; Budget 2026 says the same [S32 measure 2.5].
- **So, by law, there is no separate cash ISA limit in 2027/28**: cash can take the whole £20,000. The spec reads the revocation as preventing SI 2026/1018 from ever operating, though both come into force on 6 April 2027; legislation.gov.uk lists the revocation as an effect yet to be applied [S96]. Confirmed (§9 Q25).

**Model at 1.0.** `contribute` checks the year's subscriptions to all of a person's ISA accounts (ISA and Lifetime ISA, before the bonus) against £20,000, and Lifetime ISA subscriptions against §13.3, and reduces any excess with a warning. A cash ISA is the `uk.isa` kind with a cash allocation; no separate kind is needed.

### 13.3 Lifetime ISA †
- **Opening.** Aged 18 or over and under 40, resident in the UK (or a Crown servant or armed forces member, or their spouse) [S92].
- **Subscriptions.** Up to **£4,000** a year, counting towards the £20,000 [S92], from opening until the holder is **50** [S92]. The first payment must be made before 40 [S92]. After 50 the account stays open and keeps its growth [S92].
- **Bonus.** **25%** of qualifying subscriptions, so up to £1,000 a year [S94 Sch. para 1(1); S92], claimed by the manager for each monthly claim period (6th to 5th) and paid by HMRC within 14 days after the due date [S94 para 1–2]. The model credits it in the period of the subscription.
- **Withdrawals without a charge** [S94 paras 4, 6; S93]: on or after the holder's **60th** birthday [S94 para 4(1)]; on terminal illness (expected to live less than one year) [S94 para 4(2)]; on death [S93]; a transfer to another Lifetime ISA [S94 para 4(3)]; and for a **first-time residential purchase** of a property costing no more than **£450,000**, at least 12 months after the first payment [S94 para 6(3), (11)].
- **Withdrawal charge** on any other withdrawal: **25%** of the amount withdrawn [S94 para 5(b); S93]. HMRC's example takes the charge as 25% of the gross withdrawal: to receive £4,000, £5,333.33 is withdrawn and £1,333.33 charged [S93]. Consequence (Verifier): £4,000 paid in, £1,000 bonus, £5,000 withdrawn before 60 with no growth, £1,250 charged, £3,750 received, which is 6.25% less than was paid in.
- **20% for a home over the price cap** (from 29 October 2026): a withdrawal that would be a first-time purchase but for the price exceeding £450,000 is charged at **20%** [S95 reg 5, new Sch. paras 5(a) and 6A; S93; S32 measure 2.4]. In force 29 October 2026 for withdrawals on or after that date [S95 reg 1(3)]. Law, already in force, so not a scheduled change.
- **Proposed, not law:** a First Time Buyer ISA from April 2029 that would replace the Lifetime ISA for new savers [S32 measure 2.3]. Existing holders keep the current rules [S32]. Not modelled (§20).

**Model at 1.0.** Kind `uk.lifetime_isa` (`Role::TaxFreeWrapper`). `contribute`: £4,000 limit, nothing after the 50th birthday or if the first subscription was not made before 40 (an `Issue` on the account), bonus credited at 25%. `access`: `Open` from the 60th birthday; before that `Penalised { rate: 0.25 }`, where the rate is a fraction of the amount withdrawn. Withdrawals are `TaxFree`. **⚠ Seam:** a first home bought with Lifetime ISA money is a `BuyProperty` effect with `from` the Lifetime ISA, but no pack hook sees a property purchase, so the pack can't apply the exemption or the 20% rate (§8 S11). On death, an ISA's value passes as in §6.3, with no charge [S93].

### 13.4 On death
Part 1 §6.3. The surviving spouse's additional permitted subscription may go into a Lifetime ISA only within that product's own limits [S67].

---

## 14. Capital gains tax, accounts with a cost basis, and property sales

### 14.1 Rates and the annual exempt amount †
- **Annual exempt amount** £3,000 a year for an individual [S102 s.1K(2); S103; S33 for 2026/27 and 2027/28]. No indexation provision; s.1K(3) is omitted [S102]. It is deducted after allowable losses of the same year and before losses brought forward, and may be set against gains in whatever way is most beneficial, regardless of rate [S102 s.1K(4)–(5)]. It never makes a loss [S102 s.1K(1)].
- **Rates.** 18% and 24% [S99 s.1H(3); S103; S33]. The same two rates apply to all an individual's gains, residential property included, for disposals on or after 30 October 2024 [S125 s.7(3)]. Before then residential property had its own rates (18% and 24% from 6 April 2024, when other gains were 10% and 20%) [S105]. So the "residential property rates" in docs/07 Appendix C are now the main rates; the pack needs no separate residential rate for 2026/27 or 2027/28. Business asset disposal relief and investors' relief (18%) and the proposed Founders' relief are not modelled [S99; S32 measures 1.32–1.33; S33].
- **Which rate** [S100 s.1I; S101 s.1J]:
  - If **any** of the person's income for the year is charged at a "higher income tax rate", **all** their gains are charged at 24% [S100 s.1I(1)]. The higher income tax rates are the higher (or default higher) rate, the savings higher rate, the dividend upper rate, and from 2027/28 the property higher rate [S101 s.1J(1)]; the additional rates are not in that list as read. The spec assumes income at an additional rate is impossible without income at the higher rate below it, so it makes no difference.
  - Otherwise, gains up to the **unused part of the basic rate band** are charged at 18% and the rest at 24% [S100 s.1I(2), (7)–(9)]. The unused part is the basic rate limit **minus Step 3 income**, which is total income after allowances (s.23 Step 3) [S101 s.1J(1), (7)].
  - **Scottish and Welsh taxpayers** are treated as if they were not [S101 s.1J(6)]. So a Scottish taxpayer's gains use the **UK** basic rate limit (£37,700 [S103; S33]) and, in the spec's reading of s.1J(6), the UK higher rate test, not the Scottish bands [S101 s.1J(6); S104 confirms the s.1J(6) treatment].
  - The basic rate band is **extended** for this purpose by relief-at-source pension contributions (FA 2004 s.192(4)) and Gift Aid [S104]. Because s.1J(6) treats a Scottish taxpayer as not Scottish, the spec reads that s.192(4) (the rUK extension) applies to their gains [S104]. Whether it does is not settled; the pack extends the band, as it does for their savings and dividends, and the warning of §5.2 covers it (§9 Q5, Q37).
  - **Nil-rate income.** Step 3 income includes income charged at the starting rate for savings and the savings and dividend nil rates, because those remain part of total income (§2.8). So that income uses up the CGT band too. No source read says so in terms; the lead confirmed it (§9 Q6).
  - **Examples (Verifier)** [S103]: taxable income £20,000, gains £12,600: £9,600 after the exempt amount, all within £37,700 − £20,000 = £17,700, so tax £1,728. Gains £52,600: £49,600 taxable, £17,700 at 18% and £31,900 at 24%, tax £10,842.
- **The exempt amount and the rates.** Since the exempt amount may be set where it is most beneficial [S102 s.1K(5)], the model sets it against gains that would otherwise be charged at 24% first.
- **Losses.** A net loss of the year pays no tax and is carried forward, per person, in pack state (`end_period` records it, C9; §8 S13). Losses brought forward are used after the exempt amount, and only against gains left after it, so the exempt amount is never wasted [S102 s.1K(4)]. The spec reads them as set against gains at the higher rate first, as the exempt amount is; no source read says so (listed for the Citation Checker). A loss is not carried back, and a deceased person's losses lapse with them.

### 14.2 General investment accounts (cost basis)
- Shares and units of the same class held by one person in the same capacity are pooled as one asset (a "section 104 holding") [S106 s.104(1), (3)], and a disposal of part is a part disposal [S106 s.104(6)]. The part-disposal formula itself (TCGA s.42) and the same-day and 30-day matching rules were not read.
- **Model at 1.0:** average cost. A withdrawal of *X* from an account with value *V* and pooled cost *B* realises a gain of *X* × (1 − *B*/*V*) as `Character::RealisedGain`, and reduces the cost to *B* × (1 − *X*/*V*). A loss is a negative gain (§8 S13). Each person's gains and losses for the year are netted, then the exempt amount, then §14.1. Accepted as the 1.0 simplification, and listed (§9 Q26).
- **Income while invested.** Interest is savings income and dividends are dividend income of the owner, each year, through `characterise_growth` (§2.8, §16.1). **Model (#184):** the account takes two optional pack fields on the scenario, as the US pack's `dividend_yield` (us.md §4.1): `dividend_yield` and `interest_yield`, each a share of the account's value paid out each year (0 to 1). `characterise_growth` returns the balance × `dividend_yield` × the period's share of the year as `Character::Dividends` and the balance × `interest_yield` × that share as `Character::Interest`, to the owner; a joint account is two accounts, so each owner has their own share and their own allowances (§6, §16.2). A yield not entered is nil, and the run raises `uk.gia_yield_not_entered` for the account, with `not_entered` naming the missing fields (`dividend_yield`, `interest_yield`); entering 0 is an answer and raises nothing. The yields are assumptions, not law, so no figure changes. The income is paid out of the total return, which the core keeps in the account, and the core adds what is taxed now to the cost basis (docs/07 §7.1 step 5), up to the balance the growth leaves: income taxed each year is not taxed again as a gain on a sale. Accumulation units and notional distributions are not modelled (§10): the user enters the yield the account pays or reports.
- **Death and spouses.** On death the deceased is not treated as disposing of anything; whoever receives the assets acquires them at their market value at death [S107 s.62(1)]. Between spouses or civil partners living together, a transfer is at no gain and no loss [S107 s.58(1A)–(1B)]. **Model:** when an account passes to the survivor (§6.4), its cost basis becomes its value at death: the account is retitled with `Succession::Retitle { cost_basis: Some(value), .. }` (§8 S12, C8), not moved into one of the survivor's, which would add the bases. For a property that is not the main home, the single `cost_basis` can't hold the survivor's inherited share at market value and their own share at cost; the pack keeps the original basis and raises `uk.property_basis_at_death_not_split` for a household of two with such a property (§10).

### 14.3 Property sales †
- **Main home: private residence relief.** No tax if the person has one home, has lived in it as the main home for all the time they owned it, has not let part of it out, has not used part exclusively for business, the grounds are under 5,000 m², and it was not bought just to make a gain [S108]. Where it was the main home for only part of the period of ownership, the exempt fraction is the time it was the main home, **always counting the last 9 months**, over the whole period of ownership [S109 s.223(1)–(2)]; some absences count as residence [S109 s.223(3)].
  - **Model at 1.0** (docs/07 Appendix C): a property whose `usage` is `MainHome` gets **full** relief. Partial relief (lettings, absences, grounds over 5,000 m², business use, a second home that was once the main home) is not modelled (§10).
- **Any other property.** The gain for each owner is their share of: the sale price, less selling costs, less the purchase price, buying costs and improvement costs (not maintenance) [S110 "Work out your gain"]. Each joint owner works out the gain on their own share [S110]. Market value replaces the price for a gift, an inheritance (where the inheritance tax value is not known), or ownership since before April 1982 [S110]. The gain is taxed under §14.1 with the person's other gains, after the exempt amount.
  - **Model at 1.0:** for a sale of a fraction *q* of a property worth *V*, with selling costs *k* and `cost_basis` *B* (purchase price, buying costs and improvements, for the whole property), `property_sale` returns for each owner with share *s* a `PropertyGain` of *s* × (*q*·*V* − *k* − *q*·*B*). (The debt secured on it is cleared from the proceeds by the core; it doesn't change the gain.) `tax` adds it to the owner's gains for the year.
  - **A missing `cost_basis`.** **Orchestrator ruling (on #130):** a missing basis is taken as nil. `property_sale` returns gains from the proceeds less costs and raises `uk.property_basis_taken_as_nil`, with `gain_treated_as_whole` the amount so taxed; a general investment account with no basis treats the whole withdrawal as gain and raises `uk.gia_basis_taken_as_nil` (§14.2). The intended English, since a warning shows its code today (gap 34): for the property, "No cost basis was entered for {property}, so the whole of the proceeds less costs was taxed as gain."; for the account, "No cost basis was entered for {account}, so the whole of the withdrawal was taxed as gain." This can overstate the gain but never understates tax, as in the US pack (us.md §13.2, `us.no_cost_basis`).
  - **Owners who have died.** A gain is taxed on the people alive in the period of the sale. The share of an owner who has died passes to the survivor (§6.4), so `property_sale` gives it to them, to be taxed with their own gains under one exempt amount.
  - **Proceeds.** Proceeds may go only to a cash or taxable account (§13.1).
- **Reporting.** Tax on most UK property sales must be reported and paid within 60 days [S110]. The model pays tax in the period, so this changes nothing.
- **Purchase taxes** (stamp duty, LBTT, LTT) are part of the costs the user enters (docs/07 §5.9).

### 14.4 Model at 1.0
`tax` taxes `RealisedGain` and `PropertyGain` per person after income tax, using that person's Step 3 income and extended UK basic rate limit (§14.1). It adds a `cgt` tax line. The lines are the exempt amount used, losses brought forward used, and the tax at the lower and the higher rate. `margins` are on `PensionTaxable` income, which can change the CGT rate (a pound of pension income that reaches the basic rate limit moves a pound of gains from 18% to 24%); the finite difference in `margins` includes that effect. **The 24% cliff:** s.1I(1) charges **all** gains at 24% once any income is at a higher rate. Under the stacking of §2.8 income below the basic rate limit leaves gains in the band, and income above it means the band is used up anyway, so the spec reads this as continuous, not a cliff. The pack test of docs/07 §6.2 checks it.

---

## 15. Pension contributions: limits, the annual allowance and its taper, employer contributions

### 15.1 Relief: who, how much, until when
- Relief is given on a member's contributions to a registered scheme if the member is a **relevant UK individual** for the year [S115 s.188(1), s.189]: they have relevant UK earnings chargeable to tax (employment income, trading income, and some patent income), or are UK resident at some time in the year, or meet other residence or Crown tests [S115 s.189(1)–(2)]. Pension income, rental income, savings and dividends are not relevant UK earnings [S115 s.189(2)].
- **Limit.** Relief for a year is limited to the member's relevant UK earnings, or the **basic amount of £3,600** if that is higher [S115 s.190(1)–(2), (4)]. gov.uk says a person with no earnings can get relief on up to **£2,880 a year** paid, which is £3,600 gross with 20% relief at source [S116]. So the £3,600 is gross. The increase to £3,600 is subject to s.191(7), which limits how the relief is given (not read; gov.uk ties it to relief at source [S57; S116]).
- **Age 75.** Contributions paid after the member has reached **75** get no relief [S115 s.188(3)(a)]. That is a test of the payment date only: s.190(1) limits relief to the tax year's relevant UK earnings with no apportionment by age, and PTM044100 has none. So in the year of the 75th birthday a contribution paid before it is relieved up to the **whole year's** earnings (or £3,600), including earnings arising after the birthday (UK Verifier D1, #78; #172).
- **Employer contributions** are not the member's contributions and get no member relief [S115 s.188(3)(b)], and are not taxable earnings of the employee [S118 s.308].
- **Salary sacrifice** is entered as a lower salary and a higher employer contribution (Appendix C). For income tax this is exact. National Insurance is not modelled (§17), so its saving isn't shown.

**Model at 1.0.** `contribute` takes the person's year's `Earnings` (from streams), limits gross personal contributions with relief to max(earnings, £3,600), and after the 75th birthday gives no relief: relief at source gets no top-up and net pay gets no deduction. Contributions above the limit raise a warning and are credited without relief. In the year of the 75th birthday the limit is the whole year's, not prorated, and a contribution is taken as paid in the months before the birthday first: it is relieved up to the limit, and only a period with no month before the birthday gets none. `contribution_maximum` offers the whole limit. **Timing assumption:** contributions are not spread over the months. A contribution is taken as paid in the months before the birthday first (the Verifier's D1 case takes £12,000 as paid April to September). So in a year that straddles the birthday all of it up to the limit is relieved, and the excess over the limit raises `uk.relief_limit_exceeded`, not `uk.no_relief_after_75`. The cost of this assumption: a yearly contribution in the year someone turns 75 is treated as paid before the birthday, so it can be relieved in full where real payments would fall after it, with no `uk.no_relief_after_75` warning. Only a period that starts in or after the birthday month gets no relief, and then `uk.no_relief_after_75` names the amount.

### 15.2 The annual allowance †
- **£60,000** for 2023-24 and later years [S111 s.228(1)], unless the Treasury sets another amount by order [S111 s.228(2)]. No indexation, no freeze. [S33] shows £60,000 for 2026/27 and 2027/28.
- **What counts.** Everything paid into a DC scheme in the year by the member or anyone else, the employer included, and any increase in a DB scheme's benefits [S117]. The spec reads "the member or anyone else" as including the basic-rate relief the scheme claims, so the gross amount counts (decided, §9 Q27). The DB "pension input amount" formula was not read; the model can't compute it (§15.5).
- **Taper.** For a "high-income individual" the allowance is reduced by **£1 for every £2** of adjusted income above **£260,000**, rounded down to a whole pound, to no less than **£10,000** [S112 s.228ZA(1)–(2); S113]. A person is high-income if **adjusted income > £260,000 and threshold income > £260,000 − £60,000 = £200,000** [S112 s.228ZA(3); S113]. The reduction is (AI − £260,000) × ½ [S112 s.228ZA(1), in the text and the image].
  - **Threshold income** [S112 s.228ZA(5)]: net income (s.23 Step 2) + salary given up under salary sacrifice or flexible remuneration arrangements made on or after **9 July 2015** [S112 s.228ZA(6)] − gross relief-at-source contributions − any lump sum death benefit taxed as pension income.
  - **Adjusted income** [S112 s.228ZA(4)]: net income + any net-pay or similar relief deducted at Step 2 (s.193(4), s.194(1), and the employment-income deductions named) + the total pension input amount (which includes employer contributions) − the member's own contributions to registered schemes, which excludes contributions by the member's employer or a former employer, so employer contributions stay in adjusted income [S113, Step 4] − any lump sum death benefit taxed as pension income. **Decided (§9 Q33):** follow [S113 Step 4]; the Verifier reads s.228ZA's definitions.
  - Example (Verifier): adjusted income £300,000, threshold income above £200,000: reduction (£300,000 − £260,000)/2 = £20,000, allowance £40,000 (the spec's arithmetic from s.228ZA(1); not an HMRC example). Adjusted income £360,000 or more: £10,000.
- **No indexation** of £260,000, £200,000 or £10,000 in [S112].

### 15.3 The MPAA test in full (completes §3.7) †
- Once the MPAA applies (§3.7), money purchase inputs after the trigger are tested against **£10,000** [S114 s.227B(1)(b)].
- **Alternative chargeable amount** [S114 s.227B(1)]: (money purchase inputs − £10,000, if positive) + (DB inputs − the **alternative annual allowance**, if positive). The alternative annual allowance is **X − £10,000**, where X is the person's annual allowance for the year (with carry-forward) [S114 s.227B(2): the formula as printed still reads AA − £10,000, and the where-clause, substituted by FA 2021 Sch 5 para 13(2) as the commentary records, defines X as the annual allowance for the year with ss.228(1) and 228A], so **£50,000** without taper or carry-forward.
- **Default chargeable amount**: total inputs − the available annual allowance (the annual allowance for the year, tapered if it applies, plus any unused allowance carried forward) [S54]. The **higher** of the two applies [S54].
- **Taper and MPAA.** With a tapered allowance the alternative allowance is the tapered allowance less £10,000, and is nil at the £10,000 minimum [S113].
- **Source conflict †.** [S54] still states the alternative annual allowance for 2023-24 onwards as **£30,000** or less, and its examples use an annual allowance of £40,000. The statute gives X − £10,000, which is £50,000 at the current £60,000 allowance. The spec follows the statute (decided, §9 Q28; HMRC is not contacted).
- **No carry-forward of unused MPAA** [S54].

### 15.4 Carry-forward (limitation)
Unused annual allowance from the previous **3** tax years may be carried forward [S117; S54]. Not modelled at 1.0 (Appendix C): contributions above the allowance raise `uk.annual_allowance_exceeded`, whose text names carry-forward as a reason they may still be allowed.

### 15.5 Model at 1.0
- `contribute` adds up, per person and tax year, the gross money purchase inputs (member gross + employer) and compares them with the allowance (tapered if threshold and adjusted income allow, §15.2) and, once the MPAA applies, with £10,000 (§15.3). Above either it raises a warning; **the annual allowance charge itself is not modelled** (it is a charge on the person, usually paid through Self Assessment or by the scheme [S117]), and the contribution is still credited.
- DB inputs: the model doesn't know a DB scheme's accrual for an active member, so the allowance test ignores DB inputs. A DB member is told so in the warning text (§10).
- The taper needs the year's threshold and adjusted income, which include withdrawals settled later in the period. **⚠ Seam:** same shape as S3 (§8 S14).
- Pack state: `pension_inputs[person][tax_year]`, `mpaa_inputs[person][tax_year]`.

### 15.6 National Insurance on salary sacrifice from 2029-30 (law, not modelled)
From 2029-30 the Act lets regulations treat amounts given up for employer pension contributions under optional remuneration arrangements (salary sacrifice), above a contributions limit, as earnings for National Insurance, and requires the first regulations to set that limit at **£2,000** a year [S119 ss.1–2, new SSCBA 1992 s.4(6A)–(6E); the £2,000 first limit is in s.1(4) and s.2(4)]. The charge depends on regulations not yet made. National Insurance is not modelled (§17), so this has no effect in the model, but it is recorded as law (docs/07 §19 q16) and on the limitations list.

---

## 16. Savings, dividends, Marriage Allowance and property income

### 16.1 Savings and dividend allowances (in full)
Figures and the order of the bands are in §2.6 and §2.8: the starting rate for savings (0% on up to £5,000, reduced by other taxable income), the savings allowance (£1,000 / £500 / nil), and the dividend allowance (£500), for 2026/27 and 2027/28. Kinds that produce them:

| Kind | Interest | Dividends | Gains | Withdrawals |
|---|---|---|---|---|
| `uk.cash` (bank or building society) | savings income | — | — | not income |
| `uk.gia` (general investment account) | savings income | dividend income | `RealisedGain`, §14.2 | the gain part only |
| `uk.isa`, `uk.lifetime_isa` | tax-free | tax-free | tax-free | tax-free (Lifetime ISA charge, §13.3) |
| `uk.dc_workplace`, `uk.sipp` | not income while invested | not income while invested | — | §3, §4 |

A joint account is two accounts, one per owner (docs/07 §5.2).

A `uk.gia`'s interest and dividends are its value times the scenario's `interest_yield` and `dividend_yield` for the period (§14.2); a yield not entered is nil and says so (`uk.gia_yield_not_entered`). They are the owner's income in the year paid, so they use the starting rate for savings, the savings allowance and the dividend allowance with the owner's other income (§2.8). The run no longer raises `uk.tax_not_computed` for them.

### 16.2 Interest and dividends: who pays tax on what
Each person on their own savings and dividends, with their own allowances (§2.1, §2.8).

### 16.3 Marriage Allowance †
- **What it is.** A person may elect to give up **10% of the personal allowance**, rounded up to a multiple of £10 (so **£1,260** while the allowance is £12,570 [S120 s.55B(4)–(5); S121; S33]), to their spouse or civil partner. The giver's allowance falls by that amount [S120 s.55B(6)], and the receiver gets a **tax reduction** of the transferable amount at their basic rate: 20% (rUK), the Scottish basic rate (20%) or the Welsh basic rate (20%), so **£252** [S120 s.55B(1), (3); S121].
- **Conditions on the receiver** [S120 s.55B(2)]: the election is in force; they are not liable to tax at any rate other than these [S120 s.55B(2)(b)]: the basic rate, the property basic rate, the default basic rate, the savings basic rate, the dividend nil rate, the Scottish basic rate, a Scottish rate below the Scottish basic rate, the Scottish intermediate rate, the Welsh basic rate, the Welsh property basic rate, the dividend ordinary rate, the savings nil rate and the starting rate for savings (the two property rates have effect from 2027-28); if they have dividends at the nil rate they must not be liable at the dividend upper or additional rate; residence; and neither of them claims the married couple's allowance. gov.uk puts it as a receiver paying the basic rate, usually on income of £12,571 to £50,270, or in Scotland the starter, basic or intermediate rate, usually £12,571 to £43,662 [S121].
- **Conditions on the giver** [S120 s.55C(1)]: married to or in a civil partnership with the receiver for all or part of the year; entitled to a personal allowance; and, assuming the allowance is reduced, not liable at any rate other than those in the same list of thirteen rates as s.55B(2)(b) [S120 s.55C(1)(c)]. s.55C(2)–(3) also set an income test (hypothetical net income below the personal allowance); as read, that test is tied to the residence route in s.55C(1)(d), so it may apply only to people who meet residence through s.56(3) (§9 Q29). gov.uk says the giver's income should normally be below the personal allowance [S121]. **Decided (§9 Q29b):** the pack checks the conditions gov.uk states: the giver's income is normally below the personal allowance, and the receiver is a basic-rate taxpayer.
- **Death.** If the receiver dies in the year, s.55B(6) is ignored for that year, so the **giver's allowance is not reduced**, and the receiver still keeps the reduction [S120 s.55B(7)].
- From 2027-28 Finance Act 2026 adds the new property rates to the rate lists [S120 note].
- The reduction is a Step 6 tax reduction (§2.3), so it never makes tax negative (ITA 2007 s.29(2) limits a reduction to the tax due; s.26(1)(a) makes it "a Step 6 reduction", per the UK Verifier, #78). **Decided (§9 Q29c):** the reduction is limited to the tax due [ITA 2007 s.29(2); s.26(1)(a)].

**Decided (§9 Q29a): model it.** It is common, it is the only couple rule in UK income tax, it changes a couple's tax by up to £252 a year, and `tax` already sees both people in one call (docs/07 §6.2). It needs: a scenario decision "elect Marriage Allowance from A to B" (the household doesn't record marriage), a check each year of the receiver's and giver's conditions (if not met, no transfer that year, with a warning), and a Step 6 reduction. The election is kept in later years in law until withdrawn; the model applies it each year the conditions are met.

### 16.4 Property income in detail
- **What it is.** Profits of a UK property business (ITTOIA 2005 Part 3) [S19 new ITA s.17A]; from 2027/28 a class of its own with its own rates (§2.4, §2.6). The model takes a rental stream entered net of costs as the profit (docs/07 §5.7).
- **Finance costs on residential lets are not a deduction.** For an individual, finance costs of letting residential property (mortgage interest, for example) give a **tax reduction** instead: the rate times the lowest of the finance costs (with any carried forward), the property profits, and the person's adjusted total income (net income excluding savings and dividends, less allowances); the rate is the basic rate up to 2026/27 and the **property basic rate** from 2027/28 [S122 s.274A, s.274AA(2)–(6)]. Unrelieved costs carry forward [S122 s.274AA(4)].
  - **Model at 1.0:** not modelled. A user who enters rent net of mortgage interest gets more relief than the law allows; the form says to enter rent net of costs **other than** finance costs, and the finance-cost reduction is on the limitations list (§10). This is the lead's decision (§9 Q30).
- **Property allowance.** Gross property income of **£1,000** or less is fully relieved; above that, £1,000 may be deducted instead of actual expenses, but not so as to make a loss; it can't be used with the finance-cost reduction, or under Rent a Room [S123]. Not modelled at 1.0 (§10).
- **Losses** of a property business are carried forward against later profits of the same business; not modelled.
- Scottish and Welsh property rates from 2027/28: §2.7, §9 Q3.

---

## 17. National Insurance (limitation)
- **Not modelled at 1.0** (docs/07 §15.3, Appendix C). Take-home pay in working years is overstated, so working-year surplus is not reinvested by default (docs/07 §7.7). A run with pay in it says so in one warning, `uk.pay_tax_not_modelled` (#608); modelling it is #609.
- For scale, from [S124] and [S33]: employees pay Class 1 at 8% on weekly earnings from £242 to £967 and 2% above, in 2026/27; the thresholds are unchanged in 2027/28 except the lower earnings limit (£129 to £133) [S33; S32 measure 2.1, which says other limits stay at 2026-27 levels until 2030-31]. The self-employed pay Class 4 at 6% on profits from £12,570 to £50,270 and 2% above [S124].
- Most people stop paying after State Pension age; Class 4 stops from the 6 April after [S87].
- The salary sacrifice change from 2029-30 (§15.6) is National Insurance only.

---

## 18. Milestones (docs/07 §6.1, Appendix C)
Each is per person, carries the day-level date in its label and a citation, and resolves to a month by the convention in §9 Q11.

| Code | Date | Hook it must agree with | Source |
|---|---|---|---|
| `uk.min_pension_age` | §3.1: the 55th birthday (with the April 2028 closure note and a second milestone at 57 where it applies) or the 57th birthday | `access` on DC and SIPP accounts; a DB entitlement's earliest start | [S36; S37] |
| `uk.state_pension_age` | §11.2 table | `entitlement_streams` for `uk.state_pension`, undeferred | [S74; S75] |
| `uk.age_75` | the 75th birthday | `contribute` (no relief after it, §15.1); `on_death` (death benefits change, §6.1) | [S115 s.188(3)(a); S61; S63; S64] |
| `uk.lisa_age_60` (only for a person with a Lifetime ISA) | the 60th birthday | `access` on `uk.lifetime_isa` | [S94 para 4(1)] |

`uk.lisa_age_60` is not in Appendix C. It is added because the pack test needs a milestone for every age at which `access` changes. The lead decided to add it (§9 Q31).

---

## 19. Targets (docs/07 §7.4, Appendix C)
Each target belongs to a person (`TargetSpec` per person) and is a level of that person's **taxable non-savings, non-dividend income** (where pension withdrawals land, §4), except where stated. Savings and dividends sit above it (§2.8), so filling a target pushes them up; `margins` show the effect.

| Id | Level | rUK | Scottish taxpayer |
|---|---|---|---|
| `uk.personal_allowance` | income up to the person's personal allowance (after any taper and any Marriage Allowance given up) | PA | PA |
| `uk.basic_rate_top` | top of the basic-rate band | PA + BRL (+ relief-at-source *g*, §5.2) | **ambiguous**: the Scottish basic band ends at £16,956 of taxable income; the pack offers `uk.scottish_basic_top` (PA + £16,956), `uk.scottish_intermediate_top` (PA + £31,092, where 42% starts) and `uk.uk_basic_rate_limit` (PA + £37,700, which governs savings, dividends and gains) by name |
| `uk.higher_rate_top` | top of the higher-rate band | taxable income of £125,140, where PA is nil | `uk.scottish_higher_top` (taxable £62,430, where 45% starts) and taxable £125,140 (48%) |
| `uk.taper_start` | adjusted net income of £100,000 | same | same |
| `uk.tax_free_only` | the remaining tax-free cash of a drawdown account (not a level of income) | §3.4 | §3.4 |

Scottish figures are 2026/27 (§2.7); later years follow the figures timeline. `uk.tax_free_only` is offered only for an account under drawdown (§8 S7).

- **Decided (Orchestrator ruling on #122): `uk.basic_rate_top` for a Scottish taxpayer** is read literally: the top of the Scottish basic band (PA + £16,956 in 2026/27), the same level as `uk.scottish_basic_top`. The other Scottish levels stay available by name.
- **Decided (Orchestrator ruling on #122): Scottish targets outside Scotland.** `uk.scottish_basic_top`, `uk.scottish_intermediate_top` and `uk.scottish_higher_top` apply to a Scottish taxpayer (§2.2).
  - A drawdown phase or conversion that fills one in a plan where no one is a Scottish taxpayer in any period (the region and every move are outside Scotland) is refused: `uk.scottish_target_not_scottish_taxpayer`.
  - In a plan that is Scottish in some periods but not others, each non-Scottish period in which the phase or conversion may run raises `uk.scottish_target_outside_scotland`, and the target holds at the rest-of-UK equivalent for that period: `uk.scottish_basic_top` at `uk.basic_rate_top` (PA + BRL), and `uk.scottish_higher_top` at `uk.higher_rate_top` (taxable £125,140), the top of the higher band in each.
  - `uk.scottish_intermediate_top` has no rest-of-UK equivalent, so it is paused in that period (no room), and the warning says so.
  - Where a phase's start or end rests on a milestone or an account opening, the pack cannot tell the months without the core's timeline, so it treats that end as open and may warn in a period in which the phase does not run.
- **Edge case, kept as built (Orchestrator ruling on #122): `uk.tax_free_only` with an inherited tax-free fund.** The room is the person's own lump sum allowances left (§3.3, §3.4), until a withdrawal in the period pays taxable pension income. A beneficiary's drawdown inherited from a member who died under 75 pays only tax-free income (§6.2) and uses none of those allowances, yet a phase filling `uk.tax_free_only` still draws from it only up to the room: nothing once the person's own allowances are used up, even though every pound from that fund is tax-free.

---

## 20. Scheduled changes and proposals found in part 2

**Law on 2026-12-02** (adds to §2.12):

| From | Figure or rule | Value | Source | Note |
|---|---|---|---|---|
| dated by birth (2026–2028, 2044–2046) | State Pension age | §11.2 table | [S74; S75] | a table in the pack, not a `ScheduledChange` value |
| 2027/28 | new State Pension full rate | £250.70 a week | [S72; S73] | "proposed" by DWP, "confirmed" by GAD; the up-rating order was not found. Not a built-in figure until the order is made (§9 Q20) |
| 29 October 2026 | Lifetime ISA charge for a first home over £450,000 | 20% | [S95] | already in force; in the 2026/27 figures |
| 2027/28 | cash ISA limit | none (the £12,000 limit is revoked) | [S96; S97; S98] | §13.2, §9 Q25 |
| 2029/30 | National Insurance on salary sacrifice above £2,000 | not modelled | [S119] | §15.6 |

Frozen or fixed figures found in part 2: annual allowance £60,000, taper limits £260,000 / £200,000 / £10,000, MPAA £10,000, ISA £20,000, Lifetime ISA £4,000, CGT exempt amount £3,000, bridging limit (follows the State Pension). None has an indexation provision in the sources read [S102; S111; S112; S114]; each changes only by new law. They are frozen figures with no end date to the freeze, so "what happens when a freeze ends" (docs/07 §5.6) doesn't arise; the pack holds them flat.

**Proposed, not law** (not scheduled changes): Adjusted State Pension Triple Lock from April 2030 [S73] (§9 Q23); First Time Buyer ISA from April 2029 [S32 measure 2.3]; DB surplus to members from 6 April 2027 [S32 measure 1.19]; business asset disposal relief limit and Founders' relief from 6 April 2027 [S32 measures 1.32–1.33] (not modelled anyway); and part 1's list: the Pension Tax Allowance (§2.10, §9 Q13), the changed charge on lump sum death benefits above the LSDBA (§6.2, §9 Q9), and the Budget 2026 savings and property rates for 2027/28, 24% / 44% / 49% (§2.6, §9 Q1).

---

## 21. Default assumptions for a new plan (docs/07 §19 q12)
Issue #394. The lead decided (2026-12-06) that a new plan starts from cited defaults, each shown beside its input with its source, and that the user can change any of them. The lead's decisions on which figures to use, also of 2026-12-06, are in §21.6.

**What this section is, and is not.**
- These are the starting figures that a public source gives for a purpose of its own (regulated projections, or a policy target). They are **not** recommendations, and RetireCraft does not say that any of them is right for a household (R17). The form says what each figure is and where it comes from, and nothing more.
- Every figure below is taken from the cited publication, never chosen by whoever writes the code (R21). Where a field needs a figure that no source gives, it has no default, and this section says so.
- Figures are stated as facts with the paragraph read, not quoted, as in the rest of this file. Nothing here is quoted, so this section adds no `ATTRIBUTION.md` row. [S150] and [S151] are Crown and OBR material under the Open Government Licence; a quotation from either would need the attribution statement and an `OGL-UK-3.0` row (R24). [S143]–[S149] and [S152] are FCA and FRC publications, not under the OGL.
- All sources in this section were read on 2026-12-06.

### 21.1 What each field means in RetireCraft
From `crates/core/src/model/assumptions.rs` and docs/07 §7.5 and §7.7:
- `inflation`: one yearly rate, as a fraction, for every year of the plan.
- `returns`: for each of the five tiers (`very_aggressive`, `aggressive`, `moderate`, `conservative`, `very_conservative`), a **nominal arithmetic mean** yearly return, **before fees**. Fees are a separate yearly charge on each account (`Account::fee`), whose default is zero (docs/07 §7.7).
- `volatility`: for each tier, the standard deviation of the yearly return.
- `shape`: `LogNormal` (the default for new plans) or `Normal`.
- `deterministic_rate`: `Median` (`exp(mean of ln(1+r)) − 1`, the docs/07 default for new plans) or `Arithmetic` (the mean).
- `correlation`: one value for every pair of tiers in the interface.

### 21.2 The sources found
- **FCA projection rates** [S143 COBS 13 Annex 2 2.3R, in the sourcebook as updated in September 2026, the current-law source]. A firm's standardised deterministic projection must use an intermediate rate that reflects the investment potential of each underlying investment option, lower and higher rates 3 percentage points either side of it, and no rate above these **maximum** nominal rates:

  | Product | Lower | Intermediate | Higher |
  |---|---|---|---|
  | tax-exempt business in a wrapper or by a friendly society; personal and stakeholder pension schemes; investment-linked annuities | 2% | 5% | 8% |
  | all other products | 1.5% | 4.5% | 7.5% |

  These rates have stood since 6 April 2014 [S145 FSA 2012/63]. FCA 2026/64 (in force 25 September 2026) refers to the 2.3R differential between tax-exempt business and other products [S147 COBS 19 Annex 7.38G(2)].
  - **Charges:** contributions are accumulated net of charges at the rate [S143 2.2R(2)], and the charges are allowed for separately [S143 2.6R]. So the rates are **before charges**.
  - **Real terms:** a personal or stakeholder pension projection must be shown in real terms, using the intermediate rate of price inflation [S143 1.2R].
  - **Interactive simulations:** COBS 19 Annex 7, added by FCA 2026/64 for interactive pension simulations, prescribes no rates of return; it asks firms to base their rates on evidence [S147 COBS 19 Annex 7.3R, 7.5G(3)]. The 2.3R maximums apply to standardised deterministic projections under COBS 13.
  - **What the rates measure:** the FCA's 2017 review found 5% the best estimate for the single intermediate rate, in nominal terms, with a range of 4.4% to 5.7% [S146 §8]. It treated its forward-looking returns as **median** estimates over a horizon of about **10 to 15 years** [S146 §1 "Key principles"], for a base portfolio of 60% equities, 20% government bonds, 10% corporate bonds, 7% property and 3% cash [S146 §2]. It did not assess the 3-point spread to the lower and higher rates [S146 §1, §8]. For retail projections it also recommended 2% for long-run CPI [S146 §8].
- **FCA price inflation** [S143 COBS 13 Annex 2 2.5R]: if inflation is taken into account, the lower, intermediate and higher price inflation rates are 0%, **2.00%** and 4.00%. They have applied since 6 April 2019, when the intermediate rate fell from 2.50% [S144].
- **FCA guidance on inflation for interactive pension simulations** [S147 COBS 19 Annex 7.14R, 7.15G(3)]: a simulation must use inflation assumptions that reflect inflation over the long term, and the guidance gives the Bank of England's inflation target as an example of a long-term benchmark a firm could use.
- **FRC AS TM1 v5.2** [S148], the standard for statutory money purchase illustrations (annual pension statements and pensions dashboards), effective for illustration dates on or after 6 April 2026. Kept here as context; it is not the source of any default (§21.6).
  - Each investment is placed in a **volatility group** and given the group's **nominal accumulation rate, before charges** [S148 C.2.3, C.2.4, C.2.11]:

    | Volatility group | Volatility | Accumulation rate (v5.2) | Proposed in v5.3 [S149] |
    |---|---|---|---|
    | 1 | 0% to under 5% | 2% a year | 3% |
    | 2 | 5% to under 10% | 4% a year | 5% |
    | 3 | 10% to under 15% | 6% a year | 6% |
    | 4 | 15% and over | 7% a year | 7% |

  - The volatility is on a different basis from RetireCraft's `volatility`: it is annualised from **monthly** returns over **5 years**, net of the charges reflected in the unit price [S148 C.2.8, C.2.9].
  - Where volatility cannot be determined reliably, the investment goes in group 3 [S148 C.2.15].
  - The inflation rate is **2.5%** a year [S148 C.2.16], and stays 2.5% in the v5.3 proposal [S149].
  - Where future charges are not known and cannot reasonably be obtained or estimated, an illustration assumes 1% a year of the fund [S148 C.2.21].
  - The FRC's v5.3 consultation (26 October to 27 November 2026) proposes the rates in the last column, for illustration dates on or after 6 April 2027 [S149 §2.5, §2.10]. The FRC's technical analysis by fund type uses annualised geometric average returns [S152 §5.13, footnote 2]. It makes an explicit −1.5% prudence adjustment for groups 2 to 4 [S152 §5.5], and keeps the group 1 rate below the real gilt yield as an allowance for prudence [S152 §1.9]. So TM1's rates are compound rates with some prudence, not arithmetic means.
- **The Bank of England's inflation target** [S150]: the Chancellor's remit of 28 October 2026 re-confirms the target as **2%**, measured by the 12-month increase in the Consumer Prices Index (CPI), symmetric and applying at all times.
- **The OBR's forecast** [S151]: the October 2026 forecast has CPI inflation of 3.1% (2026), 3.4% (2027), 2.1% (2028), 2.1% (2029), 2.0% (2030) and 2.0% (2031).

### 21.3 The defaults (decided 2026-12-06, §21.6)

| Field | Default | Source | What the figure measures | Caveats |
|---|---|---|---|---|
| `inflation` | **2.0%** | Bank of England target [S150]; the same figure is the FCA's intermediate price inflation rate [S143 2.5R], the FCA review's long-run CPI figure [S146 §8], and the OBR's forecast for 2030 and 2031 [S151] | CPI, yearly, a policy target (not a forecast) | The OBR forecasts CPI above 2% through 2029; 2030 is the first year at 2.0% [S151]. One flat rate cannot follow that path (a stress test with an inflation override can, docs/07 §7.5) |
| `returns.moderate` | **5%** | FCA intermediate rate, COBS 13 Annex 2 2.3R, tax-exempt and pension products [S143] | nominal, before charges; a **maximum** for standardised deterministic projections under COBS 13, not an estimate a firm must use | The FCA review treats it as a median for a 60/20/10/7/3 portfolio over 10 to 15 years [S146 §1, §2, §8]. COBS 19 Annex 7, for interactive simulations, prescribes no rates [S147]. Assigning it to `moderate` is an editorial mapping (§21.4) |
| `returns.very_aggressive`, `aggressive`, `conservative`, `very_conservative` | **none** | — | — | The FCA's lower and higher rates are a spread of outcomes for one product, not risk tiers (§21.4). The user enters each |
| `volatility` (each tier) | **none** | no official source gives a figure (§21.5) | — | The user enters each value |
| `correlation` | **none** | no official source gives a figure (§21.5) | — | The user enters it |
| `shape` | `LogNormal` | docs/07 §7.5 (a design default, not a figure from a source) | — | — |
| `deterministic_rate` | `Arithmetic` for a plan created with a cited return default | the lead's decision (§21.6), not a source | — | docs/07 §7.5's default for new plans is `Median`; §21.6 records why a cited plan differs |

`sweep_surplus_from`, `reinvest_into` and `survivor_expense_factor` are about the household, not economic assumptions, and are outside #394. The survivor share's default is researched in §21.7 (#431).

### 21.4 How the cited figures map onto RetireCraft, and where they don't
- **The tier mapping is editorial.** No source says what a RetireCraft tier holds. Putting the FCA's 5% on `moderate` rests on the FCA review's balanced base portfolio [S146 §2]; that is our reading, not something the FCA says. TM1 maps risk to a rate by measured volatility [S148 C.2.11], and puts an investment whose volatility cannot be determined in group 3 [S148 C.2.15]; that too would be a mapping of ours if used, and it is not used.
- **Why not the FCA's lower and higher rates for other tiers.** They are a spread of outcomes around one product's expected return, 3 points either side, and each is a ceiling, not an estimate [S143 2.3R]. The FCA did not review the spread [S146 §8].
- **Before charges.** The FCA rates and TM1's are both before charges [S143 2.2R(2), 2.6R; S148 C.2.3], as RetireCraft's returns are (docs/07 §7.7). A cited default with a zero fee overstates growth, so the form asks for each account's fee (§21.6).
- **Mean or median.** RetireCraft's `returns` is an arithmetic mean μ (docs/07 §7.5). The FCA review calls its estimates medians [S146 §1], and TM1's rates are compound rates with prudence [S152]. Each is the single rate a deterministic projection compounds at. With `deterministic_rate = Median` and any volatility above zero, the deterministic line would compound at less than the cited rate. Converting a median to a mean needs a volatility, which has no source. §21.6 settles this.
- **Monte Carlo.** `Arithmetic` sets only the deterministic line. Once a volatility is entered, Monte Carlo treats the 5% as the arithmetic mean μ. The FCA review calls 5% a median [S146 §1], so the Monte Carlo median path runs a little below 5%. The lead was told this and accepted it as conservative (2026-12-06).
- **Tax.** The FCA's lower rates for "all other products" allow for tax inside the product [S146 §6]. The UK pack taxes a general investment account itself (§14), so the tax-exempt rate is the one that fits; the lower set would count the tax twice.
- **Horizon and date.** The FCA's 5% rests on a 10 to 15 year view formed in 2017 [S146 §1]. TM1's rates may change each April, and v5.3 proposes higher rates for groups 1 and 2 [S149]. A plan runs for decades. The pack's defaults change only when this section and the pack's data are updated, with a citation, like any other figure (R4).

### 21.5 No citable default: volatility and correlation (replaced by §24 for the UK pack's defaults, #614)
- **Volatility.** No figure for the volatility of a tier or an asset class was found in the FCA Handbook, the FCA's 2017 review, FRC AS TM1 or its technical analysis, the Bank of England's remit, or the OBR's forecast. COBS 13 Annex 2 allows a stochastic projection but sets no parameters for one [S143 COBS 13 Annex 2]. TM1's bands [S148 C.2.11] bound each group (group 4 has no upper bound), on a monthly, 5-year, net-of-charges basis [S148 C.2.8, C.2.9]; they give no single figure, and taking a midpoint would be a choice made by whoever writes it (R21). **No default.**
- **Correlation.** None of the sources read gives a correlation between asset classes or risk tiers; TM1 and the FCA rules are deterministic. **No default.** docs/07 §7.5 notes that 1.0 reproduces eelozano and overstates risk for a mixed household; it is a property of the engine, not a cited figure.
- ONS and DWP were not searched in depth for either figure; the search covered the FCA, the FRC, the Bank of England and the OBR.

### 21.6 Decisions (lead, 2026-12-06, unless marked)
1. **Returns. Replaced by §24 (#614): every tier has a default; the moderate tier's 5% stands.** The FCA's 5% intermediate rate (COBS 13 Annex 2 2.3R) [S143] is the default for the **moderate** tier only. Every other tier has no default. TM1 stays in this section as context, not as the source of any default.
2. **Inflation.** 2.0%, the Bank of England target [S150].
3. **Volatility and correlation. Replaced by §24 (#614): every tier has a volatility default, and there is one correlation default.** No default. A plan without them runs the single (deterministic) projection, and Monte Carlo waits until they are entered; the form says so (AGENTS rule 15).
4. **The deterministic line.** A plan created with a cited return default uses `deterministic_rate = Arithmetic`, so the line grows at the rate as entered. That fits the sources' rates, which are compound or median rates (§21.4).
5. **Fees (the Orchestrator's decision).** The cited rates are before charges. So where a cited default is shown, the form does not tell the user to enter returns net of charges: it says that the rate is before charges and asks for each account's fee. The fee default stays 0, and no cited fallback is adopted; TM1 C.2.21's 1% [S148] is context only. Since #432 (#429 row 45, accepted by the lead 2026-12-13), the fee is asked in the account form's Advanced fold, which opens on its own once a fee other than 0 is entered.
6. **Keeping it current (the Orchestrator's decision).** The 5% follows COBS 13 Annex 2 through the yearly figures procedure (R4).

### 21.7 The survivor spending share (#431)
Issue #431, the lead's ruling 5 on #429 (2026-12-13). Researched 2026-12-13; decided by the lead 2026-12-13 (below). The share is not UK law, so it sits with the other cited defaults rather than in a rule section.

**What the field is.** `Assumptions::survivor_expense_factor` (`crates/core/src/model/assumptions.rs`) is the share of the household's spending that goes on after the first death of a couple. The projection multiplies spending by it from the month after the first death (`crates/core/src/sim/survivor.rs`, `step_down`). At 1 nothing falls. A one-person plan stores 1 and never uses it (docs/07 §11.8).

**Which way is cautious.** A higher share means the plan has to pay for more spending after the first death, so a higher share is the cautious direction. At 1 (100%), nothing falls, which is the most cautious figure. No source gives 1 as a typical figure.

**The sources found.**
- **DWP, Households Below Average Income (HBAI)** [S170 §8, Table 4]. The government's official statistics on household income adjust each household's income by an equivalence scale, the modified OECD scale rescaled so that a couple with no children has a value of 1. Before housing costs, the first adult counts **0.67** and a spouse or partner 0.33, so a single adult has 0.67 of a couple's value. After housing costs, the factors are 0.58 and 0.42, so a single adult has **0.58**. The report says the scales reflect how much income households of different sizes and make-ups need to reach the same standard of living [S170 §3.4]. Its own example puts a single adult with £300 a week on the same footing as a couple with about £448 [S170 §8, Figure 2].
- **Pensions UK (formerly the PLSA), Retirement Living Standards, 2026 update** [S169], calculated by Loughborough University's Centre for Research in Social Policy and published 3 June 2026. These are yearly budgets for retirees at three standards, for one person and for two, excluding rent and mortgage costs (they assume the home is owned outright) [S169]:

  | Standard | One person | Two people | One person as a share of two (our division) |
  |---|---|---|---|
  | Minimum | £13,900 | £22,500 | 0.618 |
  | Moderate | £32,700 | £45,400 | 0.720 |
  | Comfortable | £45,400 | £62,700 | 0.724 |

  The ratios are our own arithmetic from two published figures, as §22.7 averages two ONS figures. Pensions UK publishes no ratio. Pensions UK calls the standards a guide to adjust to one's own situation [S169].
- **Not used.** The OECD's own note on equivalence scales returned "403 Forbidden", so the modified OECD scale is cited through its UK use in HBAI [S170] rather than from the OECD. ONS's Family Spending tables (spending by household type) were not searched: they compare different households, not the same household before and after a death.

**What the figures do and don't measure.**
- Both are about one person compared with a couple at the **same standard of living**. That is what the share asks: how much the survivor spends to live as the couple did. Neither source measures what widowed people actually spend.
- HBAI's before-housing-costs scale is for income that pays for everything, housing included. RetireCraft's spending is the household's total spending, so the before-housing-costs figure (0.67) is the one that fits. The after-housing-costs figure (0.58) fits spending with housing taken out.
- The Retirement Living Standards exclude rent and mortgage costs. For a survivor who still pays rent, the true share would be higher than these ratios, because rent does not halve.
- The cited figures run from 0.58 to 0.72. 0.67 is in the middle. The two higher ratios (0.72) are a little more cautious.

**Decided by the lead 2026-12-13: 0.67 (two-thirds), from DWP's HBAI before-housing-costs equivalence scale [S170 §8, Table 4].**
- It is published as a figure by a UK government department, in its official statistics on household income, so no arithmetic of ours stands between the source and the default (R21).
- It is the scale the UK's official income statistics use to compare one person with a couple, and it is a long-standing convention rather than a figure from one survey year, so it does not move each year.
- It falls inside the range the Retirement Living Standards give (0.62 to 0.72) [S169].
- **A default is defensible**, as a cited convention shown with its source, like the §21.3 defaults. It is not a measure of any household and not advice (R17).
- **Considered alternative, not chosen:** 0.72, the Retirement Living Standards' Moderate ratio [S169], the more cautious cited figure. It is our division of two published figures, where 0.67 is published as it stands. 1 (nothing falls) is the most cautious, but no source gives it as typical.
- **Where it lives (Orchestrator's seam decision on #431, R22).** The pack supplies the survivor default as a cited figure. A pack with no cited figure supplies none, and the share is then not entered. HBAI is UK data, so the UK pack carries 0.67; a US default would need its own source.
- **Keeping it current.** HBAI has used the modified OECD scales since they replaced the McClements scales after the FYE 2005 publication [S170 §8]. The yearly figures procedure checks that the latest HBAI report still uses 0.67 (R4).

**Help text for the control (draft).** "When one of you dies, the household usually spends less, but not half as much: the home, heating and many bills cost about the same for one person. This share is how much of your household's spending the plan keeps paying for after the first death. At 67%, a household spending £30,000 a year spends £20,100 a year afterwards."

**Source note beside the control (draft).** "67%: the share of a couple's income a single person needs for the same standard of living, in the scale the UK's official household income statistics use (DWP, Households Below Average Income, before housing costs)."

---

## 22. Life expectancy default for a new plan (docs/07 §11.8)

Issue #398, for the Create form's first plan (#391, docs/07 §11.8). The lead decided on 2026-12-06 to use a cited default from the ONS tables. This section sets out the sources and the figures, and §22.7 records how the lead decided to use them (2026-12-06). Numbered §22 because #396 adds §21.

**What the figures are, and are not (R17).** Each ONS figure is an average, or a survival chance, for everyone in the UK of one sex and one age, under ONS's principal projection. The default (§22.7) averages the male and female figures, so it is the simple average of the male and female figures for an age; it ignores sex and is not weighted by population. It is not a prediction for any person and not advice: it takes no account of a person's health or lifestyle, as ONS says of its calculator [S157]. The form shows it as a starting value beside its source note, and the user can change it to anything. ONS warns that projected improvements in mortality are less reliable the further they are from the projection's base year [S154 "Methodology"].

**Licence (R24).** The ONS tables are Crown copyright and may be re-used under the Open Government Licence v3.0 [S154 "Terms and conditions"; S153]. This section quotes no ONS text, so it adds no `ATTRIBUTION.md` row. Shipping any of the figures in the app needs the OGL attribution statement and an `ATTRIBUTION.md` row marked `OGL-UK-3.0`, in the PR that ships them (§22.6).

### 22.1 What the default fills
`PersonPolicy.life_expectancy_age` is a whole age (`u8`). The projection ends a person's life in the month they reach that age (`month_reaching_age` in `crates/core/src/sim/mod.rs` and `timeline.rs`). So an age of 85 funds the plan up to the 85th birthday, not through the year they are 85. This matters for the rounding (§22.5).

### 22.2 Which table (question 1)
- **Edition.** The current edition is the **2024-based** past and projected period and cohort life tables, UK, 1981 to 2074, released **15 May 2026**, from the 2024-based national population projections [S153]. Earlier editions: 2022-based (14 February 2025), 2020-based (12 January 2022), 2018-based (2 December 2019) [S159]. The tables come out about every two years with the projections [S154 "Methodology"]; the next is "to be announced" [S153].
- **Period or cohort.** A period figure uses one period's death rates for the rest of a life. A cohort figure allows for the assumed future changes in death rates for people born in the same year [S153; S154 "Methodology"]. ONS calls the cohort measure the more appropriate one for how long a person of a given age would be expected to live [S160]. The national life tables (2022 to 2024) are period figures only [S161].
- **The table.** Dataset "Expectation of life, principal projection, UK", 2024-based, `ukppp24ex.xlsx`, tabs "males cohort ex" and "females cohort ex" ("Males cohort eₓ" and "Females cohort eₓ" in its table of contents) [S154]. Each tab has a row for each exact age 0 to 100 and a column for each calendar year 1981 to 2074. The value is eₓ, the average further years of life for someone aged exactly x in that year, on cohort mortality [S154 "Methodology"].
- **Lookup.** Average age at death = x + eₓ, where x = figures year − birth year (§22.7).
- **Check against the bulletin.** At 65 in 2024, S154 gives 20.01 (males) and 22.67 (females); the bulletin rounds them to 20.0 and 22.7 [S153 §1].
- **The calculator uses the same edition.** ONS's calculator links S154 as its data [S157]. Its data file gives 20.01 and 22.67 for males and females born 1959 at 65, the same as S154 [S158].
- **Variants.** S153 also publishes high and low life expectancy variants. They are not used here; the principal projection is ONS's main projection.

### 22.3 The figures (question 2)
All the measures below come from the same 2024-based cohort mortality [S154; S155]. The table shows a plan whose figures year is 2026. The blended columns are the decided default (§22.7); the 1 in 4 and 1 in 10 ages are background and were not chosen.

| Age in 2026 | Male mean: x + eₓ [S154] | Female mean: x + eₓ [S154] | Blend: simple average of the two | Default: blend to nearest whole year | Male 1 in 4 / 1 in 10 (derived, not chosen) | Female 1 in 4 / 1 in 10 (derived, not chosen) |
|---|---|---|---|---|---|---|
| 55 | 84.08 | 87.33 | 85.705 | 86 | 92 / 96 | 95 / 99 |
| 60 | 84.50 | 87.53 | 86.015 | 86 | 92 / 96 | 94 / 98 |
| 65 | 85.17 | 87.86 | 86.515 | 87 | 92 / 96 | 94 / 98 |
| 70 | 86.03 | 88.35 | 87.19 | 87 | 92 / 96 | 94 / 98 |
| 75 | 87.32 | 89.25 | 88.285 | 88 | 92 / 96 | 94 / 98 |

In the last two columns, the 1 in 4 age is the highest whole age reached by at least 25%, and the 1 in 10 age the highest reached by at least 10% (§22.3.2).

#### 22.3.1 The mean
- **Source.** The mean is published directly: eₓ in S154.
- **It is not an even chance.** The mean is pulled down by early deaths, so more than half of a cohort outlives it. From S155's rates (§22.3.2's method), for a person aged 65 in 2026:
  - **male:** 54% reach 85 and 50% reach 86, against a mean age of 85.17;
  - **female:** 59% reach 87 and 55% reach 88, against a mean age of 87.86.
  - These shares are derived, not published.
- **Calculator.** ONS's calculator shows this average, written as the age at the last birthday; ONS's example is 87.95 shown as 87 [S157].

#### 22.3.2 1 in 4 and 1 in 10 (background, not chosen)
- **Where they appeared.** An earlier display of ONS's calculator showed, under the average, the age a person had a 1 in 4 chance and a 1 in 10 chance of living to. The calculator no longer shows them. ONS says it has recently changed the headline measures [S157], and the calculator's configuration now sets `probabilityMode: "targetAges"`. It shows the chance of reaching State Pension age, 90 and 100, in the boxes that still carry the old "1 in 4" and "1 in 10" labels in its HTML [S158].
- **Not in a table.** No ONS dataset found publishes these ages as a table. S157 points to the life tables dataset [S162] for the chances of living to different ages; that gives the chance of reaching an age, not the age reached with a 1 in N chance. S153 gives only the chance of reaching 100 at birth.
- **How the figures above were derived.** The Researcher worked them out from S155, not from the calculator.
  - S155's qₓ are calendar-year rates. Its cohort sheets give, for a year of birth b and age a, the rate in calendar year b + a [S155 "Methodology"]. The cohort sheets start at year of birth 1981, so for earlier births the same rates were read from the period sheets at age a in year b + a. This reading was checked: the cohort and period tabs agree exactly in all 8,930 cells they share, as the Verifier found. Rebuilding e₆₅ for 2026 from these rates, cut off at 100, gives 20.14 for males and 22.77 for females, against S154's 20.17 and 22.86.
  - The chance of reaching age a from age x is the product of (1 − qₖ/100,000) for k = x to a − 1. The figure is the highest whole age whose chance is at least 25% (or 10%).
  - The ages stand on S155 alone. The Verifier re-derived all 20 and confirmed them (R21).
  - **Two sit close to the 25% line.** Men aged 65 and 70 in 2026 reach 92 with a chance of 25.2% and 25.1%. A new edition could move those 1 in 4 ages by a year.
- **Limits.** Every published sheet stops at age 100 [S154; S155 "Methodology"]. The calendar-year limit depends on the sheet:
  - S154's eₓ tabs and S155's period qₓ tabs run by calendar year, 1981 to 2074.
  - S155's cohort qₓ tabs and S156's cohort lₓ tabs run by year of birth, 1981 to 2074, at ages 0 to 100, so they reach past 2074: the 1987 cohort at 99 is in 2086.
  - So the gap is people born 1976 to 1980, aged 46 to 50 in 2026. They are older than the cohort tabs and their rates come from the period tabs, which end in 2074. A 1 in N age that stops at 100 needs rates only up to age 99, and someone born in 1975 is 99 in 2074, so that cohort is covered. For a woman aged 50 in 2026, the 1 in 10 age would need rates beyond 2074.
  - ONS gives figures to age 125 only on request [S154 "Methodology"].
  - The calculator's own qₓ files run to calendar year 2209 and age 125 [S158]. They are files behind a visualisation, not a dataset release.

### 22.4 Sex, age and birth year (question 3)
- **The figures need a sex.** ONS publishes them for males and females separately. Neither S153 nor S161 gives a figure for both sexes together, and the cohort tables have none [S153; S154; S161]. There is no ONS sex-free figure.
- **A sex-free figure could only be derived.** For example, an average of the male and female tables, or a table weighted by population. That would be our construction, not an ONS figure. The lead chose the simple average (§22.7), stated as our own blend.
- **The core has no sex field.** `Person` has none, and the core stays country-free (P2). The lead decided to ask and store nothing about sex (§22.7).
- **Privacy (docs/07 §15.4).** Because nothing about sex is asked or stored (§22.7), the default raises no new privacy point. Before the decision the options were a pack per-person field, or a question on the Create form kept only in the source note; either would have put sex in the household file.
- **Age at plan start or birth year.** The table's row is an exact age x in a calendar year Y, which is the cohort born in Y − x [S154 "Methodology"].
  - **Birth year:** x = (figures year) − (birth year), the age the person reaches in that calendar year. This matches the table's cohort exactly, and is the basis decided (§22.7).
  - **Age last birthday** at the plan's start month: this equals the first basis after the birthday, and is one year younger before it.
  - The difference is at most one year of age. For a man in 2026 it is 85.02 at 64 against 85.17 at 65; for a woman, 87.78 against 87.86 [S154].
  - Either way, the table covers ages 0 to 100 and years 1981 to 2074. A plan starting after 2074, or a person over 100, has no figure.

### 22.5 Rounding to a whole age (question 4)
- **Rounding down shortens the plan.** The plan funds the person up to the month of the stored birthday (§22.1). So rounding the blend at 65 in 2026, 86.515, down to 86 ends the plan before that average age at death, and needs less money. That flatters the plan.
- **Rounding up lengthens it.** Up gives 87, a little past the average.
- **Rounding to nearest** goes up for 86.515 (to 87) and down for 87.19 at 70 (to 87).
- **The calculator writes the age at the last birthday**, which is rounding down [S157]. That is ONS's display convention, not a planning rule.
- **The 1 in 4 and 1 in 10 figures** in §22.3 are already whole ages (the highest age reached with at least that chance), so they need no further rounding.
- No source read sets a rounding rule for a planning default. The lead decided on the nearest whole year (§22.7).

### 22.6 What the app ships, and keeping it current (question 5)
- **The whole of S154's cohort sheets** is 101 ages × 94 years × 2 sexes = 18,988 values, at two decimals.
- **Trimmed**, it is about 8,100 values: years from the plan's earliest start (2026) to 2074, and ages 18 to 100. That is roughly 50 KB as text, or less in a compact table. Either fits in the pack's data, in the same format as its other figures.
- **The 1 in 4 and 1 in 10 measures** (not chosen) would have shipped qₓ rates instead, and the pack would derive the ages. Ages for people born before 1981 need the period qₓ tabs as well as the cohort tabs, so S155's cohort and period tabs together are about twice the size of the eₓ tabs unless trimmed. The derivation would be code a Verifier must check (R21).
- **A smaller alternative**, which the lead chose (§22.7), ships only the column for the figures year. The column must then be refreshed each year.
- **Keeping it current.** The column is data under the yearly figures procedure (R4).
  - Each year, the procedure checks S159 for a new edition. A new edition, expected about every two years [S154 "Methodology"], replaces the column, and the built-in year's `revision` rises.
  - Between editions, a new figures year takes the next calendar year's column from the same edition.
  - The form shows the edition ("ONS 2024-based") beside the figure.
- **Attribution.** `ATTRIBUTION.md` gets a row marked `OGL-UK-3.0` for S154, with the statement "Contains public sector information licensed under the Open Government Licence v3.0". The OGL attribution statement also goes where the form shows the source (R24, docs/07 §19 q11).

### 22.7 Decided (lead, 2026-12-06)
The lead decided: record the person's age, and use a simple ONS average that ignores sex as a starting guess the user can change. The details:
1. **The figure.** For a person aged x in the figures year, the default age at death is the simple average of the male and female cohort expected age at death, x + eₓ, from S154's "males cohort ex" and "females cohort ex" tabs. It is rounded to the nearest whole year. **Decided by the Orchestrator:** an exact half rounds up, which lengthens the plan. For 2026: 86 at 55, 86 at 60, 87 at 65, 87 at 70 and 88 at 75 (§22.3).
   - No value from age 18 to 100 in the 2026 column is exactly halfway, so the half rule changes none of them today. Ages 18, 32, 65, 79 and 82 are within 0.02 of halfway (at 65 the blend is 86.515), so a new edition could move them by a year.
2. **No sex field.** Nothing about sex is asked or stored. The core stays as it is (P2).
3. **It is our own blend, stated plainly.** ONS publishes no figure for both sexes [S153; S161]. The average is our construction from two cited ONS figures, and the source note shown beside the input says so: for example, the average of ONS's male and female figures, 2024-based cohort life tables, principal projection.
   - The arithmetic is checkable by reading. The Verifier has confirmed both inputs.
4. **Data shipped.** One column, for the 2026 figures year, ages 18 to 100: the male and female x + eₓ from S154's 2026 column, as published. The pack computes the average, so each shipped number can be checked against the source (decided by the Orchestrator). It is refreshed through the yearly figures procedure, and replaced when ONS publishes a new edition (R4, §22.6). It carries the OGL attribution and an `ATTRIBUTION.md` row marked `OGL-UK-3.0` (R24).
5. **Age.** The person's age in the figures year: the figures year minus the birth year (§22.4).
6. **Only a starting value.** The user can change it to anything. It is not a prediction or advice (R17).
7. **Not chosen.** The 1 in 4 and 1 in 10 ages (§22.3.2) stay as background. So does the principal projection's high and low variants [S153].

---

## 23. Stated defaults for pension questions left unanswered (#430)

Issue #430, the lead's rulings 1–4 on #429 (2026-12-13). Four questions on UK pensions become optional. When one is not entered, the run uses a stated default and says so in a warning, as `uk.annuity_fall_not_entered` does (§3.6; AGENTS.md rule 15). This section gives each default's reasoning and sources, and the warning's wording. Researched 2026-12-13 by the Rule Researcher, checked by the Citation Checker, and decided by the lead 2026-12-13 (each subsection says what).

**What a default here is.** A stated default is the assumption the plan makes about a fact the user hasn't given. It is not a recommendation (R17). It is chosen so that, where the choices differ, the plan errs towards showing less money rather than more ("cautious"), unless this section says otherwise. Each warning names the assumption and says which way it could be wrong.

**How the sources were read.** All pages in this section were read on 2026-12-13. Nothing is quoted, so the section adds no `ATTRIBUTION.md` row. Every source is Crown material under the Open Government Licence, except [S163] (FCA) and [S169] (Pensions UK); [S164] (OBR) is under the OGL.

### 23.1 `uk.relief`: relief at source or net pay

**How the pack models each (§5.2, §5.3, `contribute` in `crates/juris-uk/src/rules.rs`).** Under both, the gross contribution *g* goes into the pot. They differ only in what it costs the member:
- **Relief at source:** the member pays *g* less the relevant rate (20% for 2026/27), and the bands are extended by *g*, so a higher-rate taxpayer gets the rest of the relief through `tax`. The model assumes the higher-rate claim is made (§5.2).
- **Net pay:** the member pays *g*, and *g* comes off their earnings before tax, so they get relief at their marginal rate.

**What each gives, by taxpayer** (the member's cost after tax for a contribution *g* within the relief limit; the pot gets *g* either way):

| The member | Relief at source | Net pay | Which gives more relief |
|---|---|---|---|
| Pays no income tax (taxable income below the personal allowance) | 0.80*g*: relief at source still adds 20% for a non-taxpayer [S70] | *g*: no relief, since the marginal rate is 0% [S58; S70] | relief at source, by 0.20*g* |
| Scottish starter rate (19%) | 0.80*g*: relief at the Scottish basic rate [S57] | 0.81*g* | relief at source, by 0.01*g* |
| Basic rate (20%) | 0.80*g* | 0.80*g* | the same |
| Scottish intermediate rate (21%) | 0.79*g*: 20% at source and 1% through the extended Scottish basic limit, on a claim [S59 s.192(4A)] | 0.79*g* | the same |
| Higher (40%) or additional (45%) rate | 0.60*g* or 0.55*g*, through the extended limits, on a claim [S59 s.192(4)] | 0.60*g* or 0.55*g* | the same, as the model assumes the claim is made |
| Adjusted net income in the personal allowance taper | *g* comes off adjusted net income [S14 s.58] | *g* comes off net income | the same |

- **The relief limit differs too.** Under relief at source, relief is given on contributions up to the higher of relevant UK earnings and £3,600 gross. Under net pay, it is given only up to earnings [S57; S58; §15.1]. So someone earning under £3,600 gets relief on more under relief at source.
- **Where they differ, relief at source always gives more.** In the model, net pay never gives more relief than relief at source. The two differ only for a member with taxable income below the personal allowance, or in the Scottish starter band, or with earnings below £3,600.
- **In real life, the gap for net pay is mostly closed.** From 2024-25, HMRC pays the Low Earner's Pension Payment to people in net pay schemes who did not benefit from relief [S60]. The 2022 policy paper puts it at the relief they missed at the basic rate [S70]. The pack does not model it (§5.3, §9 Q17). So for a low earner in a net pay scheme, the model's net pay shows less relief than they will receive.
- **The law's default method.** A registered scheme must operate relief at source unless its rules allow net pay or gross contributions [S57]. A SIPP always uses relief at source (`crates/juris-uk/src/kinds.rs`). So relief at source is the method the law starts from, but an employer's occupational scheme may choose net pay for all its members [S57], and the spec makes no claim about which schemes use which (§5.1).

**Finding.** **Relief at source is not the cautious direction. Net pay is.** The Citation Checker's check, as #430 asks it, did not confirm relief at source as cautious. For most members (basic rate and above, earning over £3,600) the two give the same result, so the choice rarely changes a plan.

**Decided by the lead 2026-12-13: relief at source**, against the Rule Researcher's recommendation of net pay. It is the method the law starts from [S57] and the one a SIPP uses. The finding above stands: where the two differ, relief at source shows more relief, so the run must not describe it as cautious. The warning names the cases where it can overstate.
- **The recommendation not taken: net pay.** Where the two differ, it shows less relief, never more [S57; S58; S70].

**Warning, `uk.relief_not_entered`.** "How tax relief is given on this pension isn't entered, so the plan assumes relief at source: you pay in after tax, and the scheme adds basic-rate relief. If your scheme uses net pay, this can show more relief than you get if you pay no income tax, pay Scottish tax at the starter rate, or earn under £3,600 a year. The plan doesn't include the Low Earner's Pension Payment, which HMRC may pay to some people in net pay schemes. Your payslip or scheme can tell you which method it uses."

### 23.2 `uk.access_method`: flexi-access drawdown

**What the choice changes in the model (§3.4, §3.5, §3.7).**
- **Tax-free cash.** With drawdown, when the drawdown policy asks for tax-free cash first, the pack takes tax-free cash up front, up to a third of what it moves into drawdown (a quarter of the total taken from the pot), and every later withdrawal is taxable [S49; S51; S52]. With UFPLS, a quarter of each withdrawal is tax-free and three-quarters is taxable [S50]. Over the whole pot the tax-free total is the same (a quarter, up to the lump sum allowances); what differs is when it comes and so which tax years the taxable income falls in.
- **The money purchase annual allowance.** With drawdown, the MPAA is triggered by the first taxable withdrawal, not by moving money into drawdown or by the tax-free cash [S55 item 1; S56]. With UFPLS, it is triggered by the first UFPLS [S55 item 4]. So a plan that takes only tax-free cash at first, and keeps paying into a pension, keeps the full annual allowance for longer under drawdown.

**Is drawdown cautious?** Not in every case. On tax, neither choice is always better: front-loading the tax-free cash can raise or lower lifetime tax, depending on the person's other income each year. On the MPAA, drawdown is the less cautious choice for someone who takes tax-free cash first and still pays in, because it delays the trigger. For someone who has stopped paying in, the MPAA makes no difference.

**Why drawdown is still the fitting default: it is by far the more common route.** In 2025/26, of the pension pots accessed for the first time, 388,672 entered drawdown and were not fully withdrawn; 63,356 took a first partial UFPLS and were not fully withdrawn; 91,311 bought annuities; and the rest, 45.6%, were cashed in full [S163, Table 1]. Among pots kept invested, drawdown outnumbered partial UFPLS about six to one (our own arithmetic from Table 1). 64.2% of the plans entering drawdown took tax-free cash [S163]. The FCA's data cover contract-based schemes reported by firms, not trust-based occupational schemes [S163, methodology sheet], so it says nothing about how often trust-based workplace schemes offer only UFPLS.

**Decided by the lead 2026-12-13: flexi-access drawdown**, on the ground that it is the common route for a pot that stays invested [S163], not that it is cautious. The warning should name the MPAA difference, since that is the one case where the default can show a plan more room to pay in than it has.

**Warning, `uk.access_method_not_entered`.** "How money is taken out of this pension isn't entered, so the plan assumes flexi-access drawdown: tax-free cash comes first, up to a third of what is moved into drawdown (a quarter of the total taken from the pot), and later withdrawals are taxed in full. If you take lump sums instead (uncrystallised funds pension lump sums), a quarter of each one is tax-free, the tax falls in different years, and the lower limit on paying into pensions (the money purchase annual allowance) starts with your first lump sum."

### 23.3 State Pension `uprating`: "with inflation"

**Correction to #430's premise.** CPI is not the statutory minimum for the full rate of the new State Pension. Re-read on 2026-12-13: s.150A covers the full rate of the State Pension under Pensions Act 2014 s.3(1) and the basic pension, and if earnings have risen, it requires a draft order raising them by **at least the rise in earnings** [S83 s.150A(1)(za), (2)]. It mentions neither prices nor 2.5% [S83]. The prices review in s.150 includes the deferral increments under Pensions Act 2014 s.17 [S168 s.150(1)(p)], but the duty to raise by at least the rise in prices covers only the sums listed in s.150(3), and the increments are not among them [S168 s.150(2)(a), (3)]. The protected payment rises with CPI under Pensions Act 2014 Sch 2 para 4 (§11.1, §11.3) [S130]. So §11.4 stands: in law, the floor for the full rate is earnings growth, and the triple lock is policy.

**Is "with inflation" cautious?** Yes, in expectation.
- It grows the State Pension with the plan's inflation assumption, 2.0% a year by default (the Bank of England's CPI target, §21.3) [S150]. That keeps its value constant in today's money.
- The law's floor is the rise in earnings [S83 s.150A(2)]. The OBR's long-term projections assume average earnings grow 3.7% a year, with labour productivity growth of 1.4% a year [S164 Table 2.1], so faster than prices.
- The OBR's baseline also assumes the triple lock (the highest of earnings growth, CPI and 2.5%) stays in place beyond this Parliament, in the absence of a firm alternative policy [S164 paras 1.22, 3.51]. Budget 2026 announced an adjusted triple lock from April 2030 [S73] (§11.4).
- So on the law's floor and on current policy, the State Pension is expected to rise faster than "with inflation" shows. The default understates it, which is the cautious direction. It is not certain: in a year when earnings rise less than prices, the law's floor is below CPI.
- **Never a cut.** The law only provides for raising the rate: s.150A(2) requires an increase if earnings have risen, and nothing in it lowers the rate [S83]. The pack floors State Pension uprating at zero: when a stress test's inflation goes below zero, the State Pension stays level rather than falling. The floor is our modelling choice (the Orchestrator's decision, #430), consistent with s.150A rather than taken from it; s.150A measures earnings, not prices, and is silent on a fall.

**Decided by the lead 2026-12-13: "with inflation"** (the stored value `prices`). It is the cautious choice against both the statutory floor [S83] and current policy [S164; S73], and it is simple to explain.

**Warning, `uk.uprating_not_entered`.** "How this State Pension rises each year isn't entered, so the plan assumes it rises with inflation, keeping its value in today's money. The law requires it to rise at least as fast as average earnings, and government policy (the triple lock) can raise it by more, so it may rise faster than the plan shows."

### 23.4 Defined-benefit `revaluation` and `indexation`: "with inflation"

**The statutory minimums, for a private-sector (non-public-service) scheme.**
- **Revaluation in deferment** (for a member who has left the scheme before normal pension age, on the pension above any guaranteed minimum pension): the rise in prices, capped at **5% a year** for pension built up before the 2008 Act commencement day and **2.5% a year** for pension built up on or after it [S166 Sch 3 para 1(1D), para 2(3), (3A)]. DWP gives that day as 6 April 2009, and says CPI has been the measure of prices since 2010 [S165 paras 5.2, 5.4]. For the revaluation period 1 January – 31 December 2026 (members reaching normal pension age in 2027), the Order sets 3.5% (higher) and 2.5% (lower) [S91 art. 2; S165 paras 5.11, 6.1, 6.3].
- **Indexation in payment:** CPI capped at **5% a year** for pension built up from 6 April 1997 to 5 April 2005, and **2.5% a year** for pension built up from 6 April 2005; **no statutory increase** for pension built up before 6 April 1997 [S165 para 5.8; S89 s.51]. The indexation rate is the same as the order's one-year revaluation rate [S165 para 5.10]. Schemes may pay more [S165 para 5.9].
- **Public service schemes** are outside s.51 (§12.3). Their pensions rise each April with the September-to-September rise in CPI, 3.8% from 6 April 2026; [S167] gives no cap.
- **Guaranteed minimum pensions** (from contracted-out service before 6 April 1997) have their own rules, which were not read. The revaluation order excludes them [S165 para 4.1].
- This answers part of §9 Q24 (which service takes which cap). The Citation Checker should confirm it against [S165] and [S166] before Q24 is closed.

**Is "with inflation", uncapped, a fair stand-in?**
- **At the default inflation it matches the law for most service.** With the plan's inflation at 2.0% [S150], below both caps, "with inflation" gives the same growth as the statutory minimum for revaluation of any service, and for indexation of pension built up from 6 April 1997.
- **It is optimistic** in three cases: when inflation is above a cap (a stress test with high inflation, or a year like 2026, when CPI of 3.5% was above the 2.5% cap [S165 para 5.12]); for pension built up before 6 April 1997, which has no statutory increase in payment, though schemes may pay one; and for any guaranteed minimum pension.
- **It is exact** for a public service scheme, as far as [S167] shows (it gives no cap).
- **It is pessimistic** for a scheme whose rules pay more, such as increases linked to RPI.
- **Never a cut.** The revaluation rules give an additional amount, the lesser of the rise in prices and the cap [S166 Sch 3 para 1(1D), para 2(3), (3A)], and s.51 requires pensions in payment to be increased [S89 s.51(2)]; neither provides for a reduction. So the pack floors DB revaluation and indexation at zero when a stress test's inflation goes below zero. The provisions read (Sch 3 paras 1–2 and s.51) are silent on a fall in prices, and s.54, which defines s.51's appropriate percentage, was not read, so the zero floor is our modelling choice (the Orchestrator's decision, #430), consistent with those sources rather than taken from them.
- So it is a fair stand-in at the plan's default inflation, and slightly optimistic in general. The cautious alternative that never overstates the law, "not at all", would understate almost every real scheme by the whole of inflation, so it is not a fair stand-in. A capped "statutory minimum" choice is not offered at 1.0 (§9 Q24, §10).

**Decided by the lead 2026-12-13: "with inflation"** for both. The warning must state the simplification: that the law's minimum is capped and leaves out service before 6 April 1997, and that the scheme's own rules decide.

**Warning, `uk.revaluation_not_entered`.** "How this pension grows before it is paid isn't entered, so the plan assumes it grows with inflation. For many private-sector schemes the law only requires growth with prices capped at 5% a year for pension built up before 6 April 2009, and 2.5% a year after. If inflation is above the cap, or your scheme gives less, it grows more slowly than the plan shows. Your scheme can tell you which applies."

**Warning, `uk.indexation_not_entered`.** "How this pension rises once paid isn't entered, so the plan assumes it rises with inflation each year. For many private-sector schemes the law only requires rises with prices capped at 5% a year for pension built up from 6 April 1997 to 5 April 2005, and 2.5% a year after that, and none for pension built up before 6 April 1997. If your scheme gives less, your pension rises more slowly than the plan shows. Your scheme can tell you which applies."

### 23.5 Summary (decided by the lead 2026-12-13)

| Field | #430's provisional default | Decided | Cautious? | Main source |
|---|---|---|---|---|
| `uk.relief` | relief at source | **relief at source** (the Rule Researcher recommended net pay) | no: net pay is; the warning says where relief at source can overstate | [S57; S58; S60; S70] |
| `uk.access_method` | drawdown | **drawdown** | not always (it can delay the MPAA); chosen as the common route | [S163; S55; S56] |
| State Pension `uprating` | with inflation | **with inflation** | yes, in expectation | [S83; S164] |
| DB `revaluation` | with inflation | **with inflation** | matches the law at 2% inflation for post-1997 service; slightly optimistic otherwise | [S165; S166; S167] |
| DB `indexation` | with inflation | **with inflation** | as revaluation; optimistic for pre-1997 service | [S165; S89; S167] |

---

## 7. How this spec maps onto Appendix E

| Case | Expressible? | Note |
|---|---|---|
| 1. Partly crystallised pot at the allowance cap | Yes for one withdrawal; **no** if both pots are drawn in one period | §3.3, §8 S1 |
| 2. MPAA, then a contribution next year | Yes | The trigger year itself is the problem, §3.7, §8 S3 |
| 3. Scottish taxpayer with savings and dividends | Yes, within `tax` | Q6 confirmed; Q5 unsettled, warned. §2.9, §9 Q5, Q6 |
| 4. Relief at source, higher-rate taxpayer | Yes, if `contribute`'s effects reach `tax` in the same period | §5.2, §8 S5 |
| 5. DB with commutation and bridging | Stream and step-down yes; the lump sum's allowance cap **only** if no earlier withdrawal on the path has used LSA; capped indexation no | §12.4, §12.5; §8 S9, S10 |
| 6. Death before 75 with a surviving partner | ISA yes; pension conflicts with §5.9/§15.3; the State Pension stops (§11.7); a general investment account passes at market value, which needs a cost-basis reset | §6.4, §14.2; §8 S6, S12 |
| 7. A couple filling bands | Yes | §4 |
| 8. A scheduled change inside the plan | Yes | §3.1. Note the access can close again in April 2028 |
| 14. A mortgage cleared from a tax-free lump sum | The lump sum into cash: **no** (S2). The later rise in contributions: yes, within §15's limits | §8 S2, §15 |
| 16. Part-time work from 60 | Yes. `contribute` applies relief, the £3,600/earnings limit and the annual allowance to the scaled contributions; the employer's share follows the scaled stream | §15.1, §15.5 |
| 17. Downsizing | Yes. `property_sale` on a `MainHome` returns no gain (full private residence relief); the secured debt is cleared by the core; purchase taxes are in the costs | §14.3 |
| 18. A second property sold at a gain | Yes. A `PropertyGain` per owner by share; `tax` applies the £3,000 exempt amount and 18%/24% by the owner's unused UK basic rate band. Only after a death does the single `cost_basis` per property fall short | §14.1, §14.3; §8 S12 |
| 19. A milestone as an anchor | Yes. A bridging stream ends at `uk.state_pension_age`; the month follows the §9 Q11 convention | §11.2, §12.5, §18 |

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
- **S9. Growth with a cap or a floor.** `GrowthRule` is `Inflation`, `Fixed` or `None`. The State Pension "triple lock" assumption (the higher of prices and 2.5%, §11.4), DB indexation at the statutory minimum (prices capped at 5% or 2.5%, §12.3) and DB revaluation in deferment (the same caps, §12.2) are each a function of the period's inflation. Under a fixed price level they can be turned into a `Fixed` rate, but on a Monte Carlo `PriceLevel::Path` they can't. Option: `GrowthRule::Inflation { floor: Option<f64>, cap: Option<f64> }`. Without it, these streams take plain prices, which overstates LPI pensions in high-inflation paths and understates the triple lock in low-inflation ones.
  - **Decided** in PR #18: floor and cap on inflation growth (C7). See docs/seam-walkthrough.md §3.
- **S10. `entitlement_streams` can't see pack state.** It takes no `PeriodCtx` and no state, and its effects are computed once for the run. A DB lump sum (§12.4) is capped by the LSA and LSDBA **available when it is paid**, which depends on DC withdrawals earlier on the same path, and those differ between Monte Carlo paths. So the cap is right only if no earlier withdrawal used the allowance. Options: pay one-time entitlement lump sums through a per-period hook with `PeriodCtx` (as `annuity_purchase` is), or let `entitlement_streams` return a request that the core settles in the period it falls due. The same applies to any entitlement amount that depends on state.
  - **Decided** in PR #18: handled through C4. See docs/seam-walkthrough.md §3.
- **S11. No pack hook for a property purchase.** A first home bought with Lifetime ISA money (§13.3) is a `BuyProperty` with `from` a Lifetime ISA. `access` gives one answer per account per period, so a withdrawal before 60 is always charged 25%, and the pack can't see the purchase to apply the exemption (price ≤ £450,000) or the 20% rate. Options: a `property_purchase` hook, or list a Lifetime ISA-funded first home as not modelled.
  - **Decided** in PR #18: listed as a limitation. See docs/seam-walkthrough.md §3.
- **S12. Cost basis after death.** On death the survivor acquires the deceased's investments at market value (§14.2). `SurvivorChanges` must be able to reset a transferred account's cost basis to its value. For property, `Property::cost_basis` is one number for the whole property, not per owner, so after a death the survivor's inherited share (market value) and their own share (original cost) can't both be held. Options: a basis per owner, or a `SurvivorChanges` effect that rewrites the property's basis as a weighted figure (exact only for a later sale of the whole property).
  - **Decided** in PR #18: cost basis set on retitling (C8); a split basis for property is a limitation. See docs/seam-walkthrough.md §3.
- **S13. Losses.** A withdrawal from a general investment account or a property sale can realise a loss. docs/07 doesn't say whether `IncomeParts` may carry a negative `RealisedGain` or `PropertyGain`. Losses of the same year are set against gains before the exempt amount, and unused losses carry forward (§14.1), which needs pack state per person. Option: allow negative gains in `IncomeParts` and let `tax` return an effect for losses carried forward (as `contribute` does), or list losses carried forward as not modelled.
  - **Decided** in PR #18: negative gains allowed (C9). See docs/seam-walkthrough.md §3.
- **S14. Limits that depend on the whole year's income.** The annual allowance taper (§15.2) needs threshold and adjusted income, which include the period's pension withdrawals and gains, settled in step 9 after `contribute` (step 2). Same shape as S3. The pack can use the income known at step 2 (streams) and say so in the warning, or test the allowance after settle if the seam adds a hook there.
  - **Decided** in PR #18: tested at `end_period`. See docs/seam-walkthrough.md §3.

---

## 9. Open legal questions for the lead

- **Q1. 2027/28 savings and property rates.** Law: 22% / 42% / 47% [S18; S20]. Budget 2026 proposes 24% / 44% / 49% in Finance Bill 2026-27 [S32; S33; S34]. Which goes in as the `ScheduledChange` until that Bill is enacted?
  - **Decided (lead, 2026-12-03):** The law (22% / 42% / 47%) as the `ScheduledChange`. Budget 2026's rates are a proposal, listed in §20 and not modelled (§2.6, §2.12).
- **Q2. Is 2027/28 a known year?** Finance Act 2026 imposes the charge and main rates only for 2026-27 [S16 ss.1–3]. The 2027-28 charge and main rates are for Finance Bill 2026-27 [S32 measure 1.3]. The personal allowance and limits for 2027/28 are already law (§2.12). Ship 2027/28 as a built-in year from [S33], or only as scheduled changes?
  - **Decided (lead, 2026-12-03):** 2026/27 is the latest built-in year. The 2027/28 figures already in law go in as `ScheduledChange`s. 2027/28 becomes built-in at the yearly figures procedure after Finance Bill 2026-27 is enacted (§2.6, §2.12).
- **Q3. Scottish taxpayers' property income from 2027/28** (§2.7): Scottish rates, Scottish property rates, or UK property rates? Depends on Treasury commencement regulations under FA 2026 s.8, not found.
  - **Decided (lead, 2026-12-03):** Scottish rates (today's treatment), with a warning that commencement regulations may change it (§2.7).
- **Q4. Scottish 2027/28 bands and rates** are not published. Index from 2026/27, or hold the higher, advanced and top limits flat as [S28] assumes?
  - **Decided (lead, 2026-12-03):** Follow [S28]: hold the limits it holds flat (as `ScheduledChange`s), and index the rest by the pack rule. Warning that the bands are not published (§2.7).
- **Q5. Relief at source for a Scottish taxpayer.** Does s.192(4) also extend the **UK** basic and higher rate limits that govern their savings and dividends, in addition to s.192(4A)? The text of (4) is not limited to non-Scottish taxpayers [S59].
  - **Decided (lead, 2026-12-03):** Read s.192(4) as written: it extends the UK limits too (§2.11, §5.2).
  - **Reopened by the Verifier's finding D5 (#243), and decided again as uncertain (lead, 2026-12-04).** Two readings are tenable, and no authority is directly on point:
    - **Only the Scottish limits move.** s.192(4) applies only if income tax "at the higher rate or the additional rate" is chargeable [S59 s.192(4)], and those are main rates [S136 s.6(1)]. A Scottish taxpayer's non-savings income is charged at Scottish rates [S3 s.11A], their savings at the savings rates [S134 s.11D] and their dividends at the dividend rates [S135 s.13], so (4)'s condition is never met. SI 2015/1810 art 3(4) had added the Scottish higher and additional rates to (4) [S138]; SI 2017/468 reg 3(2) took them out and reg 3(3) inserted (4A), which extends the Scottish limits [S139]; SI 2018/459 art 3(2) narrowed (4A) to the Scottish basic rate limit and the Scottish limits above it, from 6 April 2018 [S140]. Where a devolved taxpayer's UK limits are meant to move, the drafter says so: (4B) names the Welsh higher and additional rates [S59 s.192(4B); S141], and Gift Aid extends both sets of limits for a Scottish taxpayer expressly [S137 s.414(2)(b)]. HMRC's guidance does not say the UK limits move for a Scottish taxpayer [S57; S142].
    - **The UK limits move too (the pack's reading).** Each provision that sets a Scottish taxpayer's savings and dividend tax decides it as if they were not a Scottish taxpayer: the savings rates [S134 s.11D(6)], the dividend rates [S135 s.13(5)] and the savings allowance tier [S6 s.12B(8)(a)(iv), (b)(iv)]. Inside that assumption the person's income is charged at the higher rate, so s.192(4)'s condition can be met and the UK limits extended. HMRC applies s.192(4) under the same assumption for gains [S104 CG21204, with S101 s.1J(6)] (Q37).
    - **Example** (the Verifier's D5, `docs/verifier/uk-2026.md`): a Scottish taxpayer with £45,000 of earnings, £2,000 of interest and £4,000 of dividends, paying £5,000 gross at source, owes **£7,127.32** with the UK limits extended (what the pack charges) and **£7,409.82** without: the UK basic rate limit stays £37,700, so the savings allowance is £500 and £730 of dividends reach the upper rate.
    - **Decision:** keep the calculation; the UK limits stay extended for a Scottish taxpayer who pays in at source. No figure or test changes. The run warns `uk.scottish_relief_extension_unsettled` where the other reading changes the household's tax, through the savings or dividend tax, the savings allowance, capital gains tax or a Marriage Allowance. It gives both taxes and the difference, so the user can see how much rests on the reading (§5.2). The warning states the dependence and does not advise (R17).
- **Q6. Nil-rate income and the bands.** Confirm that income at the starting rate for savings, the savings nil rate and the dividend nil rate uses up the basic-rate band (§2.8, inferred from [S6 s.12B(8)], [S68], [S69]). Same question for a Scottish taxpayer's savings counted against the UK limits (§2.9).
  - **Decided (lead, 2026-12-03):** Confirmed: nil-rate income uses up the band, in both cases (§2.8, §2.9, §14.1).
- **Q7. NMPA 2028 for people aged 55–56 on 6 April 2028.** Must a drawdown or UFPLS that started before 6 April 2028 stop until 57? Sources read state only the age switch [S36; S37].
  - **Decided (lead, 2026-12-03):** Funds already designated before 6 April 2028 keep paying. New access waits until 57. Warning `uk.nmpa_transition_unsettled`. The Verifier confirms against FA 2022's transitional provisions (§3.1).
- **Q8. The two-year rule.** HMRC's manual says it ends for payments from 28 October 2026 [S63–S65]; Budget 2026 says Finance Bill 2026-27 will do it [S32]; gov.uk's citizen page still states it [S61]. No effect on the model's numbers (§6.2).
  - **Decided (lead, 2026-12-03):** Follow HMRC's manual: it ends for payments from 28 October 2026. No numbers change (§6.2).
- **Q9. Lump sum death benefits above the LSDBA.** Budget 2026 proposes changing how the excess is charged, retrospectively [S32 measure 1.17].
  - **Decided (lead, 2026-12-03):** The law as it stands. The proposal is listed in §20 (§6.2).
- **Q10. Inflation-linked annuity and the MPAA.** Is an RPI- or CPI-linked lifetime annuity one that "cannot decrease except in prescribed circumstances" [S56] (SI 2006/568, not read)? Decides whether `escalation: Inflation` sets `mpaa_triggered`.
  - **Decided (lead, 2026-12-03):** An RPI- or CPI-linked lifetime annuity does not trigger the MPAA. The Verifier confirms against SI 2006/568 (§3.6).
  - **Corrected (#175, Verifier finding D4):** SI 2006/568 reg 2(2)(a) allows falls only in line with RPI, or by no more than it [S131; S132]. An RPI-linked annuity, or one with a 0% floor, does not trigger the MPAA; one that can fall by more than RPI allows, such as CPI-linked with no floor, does (§3.6).
  - **Decided (Orchestrator ruling on #175):** with the account's `annuity_fall` not entered, a price-linked annuity is taken to trigger the MPAA, with a warning: it matches the projection (prices with no floor) and can't overstate the allowance. The setting stays per account for 1.0 (§10).
- **Q11. The birthday and death month convention** (§1 point 3): open in the birthday month, or the month after?
  - **Decided (lead, 2026-12-03):** The birthday month (§1).
- **Q12. Allocating the personal allowance in 2026/27.** s.25(2) requires the allocation that gives the least tax [S11]. May the pack set it against NSND first, then savings, then dividends, or must it search?
  - **Decided (lead, 2026-12-03):** The fixed order: non-savings, non-dividend income first, then savings, then dividends. Listed in §10 as a simplification of s.25(2) (§2.8, §2.11).
- **Q13. The Pension Tax Allowance** (§2.10) is proposed for 2027-28 to 2029-30. Model it if Finance Bill 2026-27 enacts it, or list it as a limitation?
  - **Decided (lead, 2026-12-03):** List it (§10). Modelled only if enacted, through the yearly figures procedure (§2.10).
- **Q14. Small source discrepancies:** "Over £125,141" [S24] vs "Over £125,140" [S25; S33]; PTM173000's legislation references don't match the statute's numbering (see Q19); [S33] says "Pensions Tax Allowance" and £13,037 where [S35] says "Pension Tax Allowance" and £13,036.40.
  - **Decided (lead, 2026-12-03):** Follow the primary source in each case: £125,140; "Pension Tax Allowance" and £13,036.40 (§2.6, §2.10).
- **Q15. Inherited pensions** (docs/07 conflict, §6.4): model at 1.0 or not? **Answered by the lead, 2026-12-02:** model them. A pension inherited by the surviving partner becomes a beneficiary's drawdown account (`uk.beneficiary_drawdown`), tax-free when the member died before 75 and taxable from 75, never triggering the MPAA (docs/07 §19 q19; `docs/seam-walkthrough.md` section 5).
  - **Decided (lead, 2026-12-03):** Already answered.
- **Q16. The £100,000 income limit after the freeze.** Not in the s.57 indexation list as read [S13]. Confirm that it stays at £100,000.
  - **Decided (lead, 2026-12-03):** Confirmed: it stays at £100,000 (§2.5).
- **Q17. Low Earner's Pension Payment** [S60]: the current page gives no amount; a 2022 policy paper gives a formula (relief not already received at the basic rate) [S70]. Recommend listing as not modelled.
  - **Decided (lead, 2026-12-03):** List it (§5.3, §10).
- **Q18. Scottish status for part of a year.** [S30] and [S31] give status "for" a tax year; the spec reads that as one status for the whole year with no apportionment, but no source read says so in terms (§2.2).
  - **Decided (lead, 2026-12-03):** Accept: one status for the whole year (§2.2).
- **Q19. ITEPA section numbers: the statute and PTM disagree.** On legislation.gov.uk, s.637P is headed "Individual's lump sum allowance" (£268,275) [S44], s.637Q "Availability of individual's lump sum allowance" [S45] and s.637R "Individual's lump sum and death benefit allowance" (£1,073,100) [S46]. PTM173000 instead cites s.636Q for the LSA, s.637R for relevant benefit crystallisation events and s.637S for the LSDBA [S41]; PTM171000 cites ss.637P and 637Q [S39]; PTM172000 cites s.637S for the relevant lump sums [S40]. The spec follows the statute, because the section headings and amounts on legislation.gov.uk are the law and the manual is guidance; s.637S itself was not read. No figure depends on which numbering is right.
  - **Decided (lead, 2026-12-03):** Accept: follow the statute.
- **Q20. The 2027/28 State Pension rate.** DWP publishes £250.70 a week as "proposed" [S72]; GAD says the Secretary of State formally confirmed the increase on 28 October 2026 [S73]. The 2027 up-rating order was not found. Ship £250.70 in the 2027/28 built-in year now, or only once the order is made? (Same question as Q2 for the tax figures.)
  - **Decided (lead, 2026-12-03):** Only once the up-rating order is made (the rule above) (§11.1, §20).
- **Q21. State Pension age: what is not settled.** (a) The third State Pension age review has published no outcome [S84; S126]; the spec models only the timetable in law. (b) Northern Ireland's own pensionable-age legislation was not read; the spec assumes the Great Britain timetable [S74] for `nir`. Confirm both.
  - **Decided (lead, 2026-12-03):** Confirmed, both (§11.2).
- **Q22. Deferral arithmetic.** The statute gives 1/9 of 1% per whole week [S78; S79 reg 10], which is 5.777…% for 52 weeks; gov.uk gives 5.8% and £13.99 a week on £241.30 where the statute gives £13.94 [S80]. The spec follows the statute. And the model has months: how many whole weeks does a deferral from a day-level State Pension age to a claim month count? Proposed: whole weeks from the State Pension age date to the first day of the claim month.
  - **Decided (lead, 2026-12-03):** Follow the statute. Accept the proposed week count (§11.3).
- **Q23. The triple lock.** It is not law: s.150A requires only an increase of at least earnings growth [S83], and the Adjusted Triple Lock from April 2030 is an announcement [S73]. Which uprating should a new UK scenario default to (prices, or the higher of prices and 2.5%)? The default is a setting, not advice (docs/07 §15.1), and the higher-of option needs S9.
  - **Decided (lead, 2026-12-03):** Prices (CPI) by default. The triple lock and the Adjusted Triple Lock are not law; listed in §10. No higher-of option at 1.0, so no S9 seam change (§11.4).
- **Q24. DB statutory minimums.** (a) Pensions Act 1995 s.51 uses "the commencement day" for the 5%/2.5% split, which the text read doesn't define; the amendment notes put it at 6 April 2005 [S89]. (b) The s.51(2) duty is to increase by "the appropriate percentage", defined in s.54, which was not read; the spec describes it through the s.51(3)–(4) exemption test. (c) Which accrual takes the lower (2.5%) revaluation cap, and how Schedule 3 para 1 applies the percentages, was not read [S90]. Confirm before the pack offers "statutory minimum" as a choice.
  - **Decided (lead, 2026-12-03):** No "statutory minimum" choice at 1.0. The user enters revaluation and indexation rates. Listed in §10 (§12.2, §12.3).
- **Q25. The cash ISA limit in 2027/28.** SI 2026/1018 (£12,000 for under-65s from 6 April 2027) is revoked by SI 2026/1218 reg 12, and both come into force on 6 April 2027 [S96; S97]; HMRC says the £20,000 cash limit is kept [S98]. The spec reads this as: no separate cash limit in 2027/28. Confirm.
  - **Decided (lead, 2026-12-03):** Confirmed: no separate cash limit in 2027/28 (§13.2).
- **Q26. Cost basis of a general investment account.** The model uses average cost over the whole account (§14.2), which matches a single section 104 pool of one holding [S106] but not an account holding several different investments, each its own pool, nor the same-day and 30-day matching rules. Accept as the 1.0 simplification and list it?
  - **Decided (lead, 2026-12-03):** Accept and list it (§14.2, §10).
- **Q27. What counts in the annual allowance test and adjusted income.** (a) The spec reads gov.uk's description of what counts, payments by the member or anyone else [S117], as counting the gross relief-at-source contribution (member's net payment plus the basic-rate relief); the DC pension input amount section (FA 2004 s.233) was not read. (b) ~~Whether adjusted income deducts the employer's contributions.~~ Closed after the citation check: PTM057100 Step 4 excludes the employer's contributions from the member contributions deducted, so they stay in adjusted income [S113]; the same page confirms that threshold income deducts the gross relief-at-source amount.
  - **Decided (lead, 2026-12-03):** (a) Count the gross relief-at-source contribution (§15.2).
- **Q28. The alternative annual allowance.** Statute: X − £10,000, so £50,000 at the current £60,000 allowance [S114 s.227B(2)]. PTM056510: £30,000 or a lesser amount for 2023-24 onwards [S54]. The spec follows the statute; the lead should confirm, and the conflict may be worth reporting to HMRC.
  - **Decided (lead, 2026-12-03):** Follow the statute. Don't contact HMRC (§15.3).
- **Q29. Marriage Allowance.** (a) Model it (the Researcher's advice, §16.3) or list it? (b) As read, the giver's income test in s.55C(2) may apply only to people who meet residence through s.56(3); gov.uk says the giver's income should normally be below the personal allowance [S120; S121]. Which does the pack check? (c) The reduction is a Step 6 reduction [ITA 2007 s.26(1)(a)]; the limit to the tax due is in s.29(2) (found by the Verifier, #78; s.26 does not give it).
  - **Decided (lead, 2026-12-03):** (a) Model it. (b) The pack checks the conditions gov.uk states: the giver's income is normally below the personal allowance, and the receiver is a basic-rate taxpayer. (c) The reduction is limited to the tax due [ITA 2007 s.29(2)], and is a Step 6 reduction [s.26(1)(a)].
- **Q30. Finance costs on residential lets.** Not modelled at 1.0 (§16.4). Recommended: the rental form asks for rent net of costs other than mortgage interest, and the limitations list names the finance-cost reduction. Or model the reduction at the basic rate (the property basic rate from 2027/28) as a Step 6 reduction from a "finance costs" field on the stream?
  - **Decided (lead, 2026-12-03):** The recommended option: rent net of costs other than mortgage interest, and the finance-cost reduction listed in §10 (§16.4).
- **Q31. A milestone for Lifetime ISA access at 60.** The pack test needs a milestone for each age at which `access` changes (docs/07 §6.1). Add `uk.lisa_age_60` (§18), or exempt it from the test?
  - **Decided (lead, 2026-12-03):** Add `uk.lisa_age_60` (§18).
- **Q32. PCLS above the allowance, worked example.** [S49 example 8] states that £3,750 is not a PCLS. That is the excess over the applicable amount (£101,250), although the available allowance caps the PCLS at £100,000 (excess £5,000). Which figure does HMRC intend? The model caps the PCLS at the permitted maximum regardless (§3.4, §12.4). Found by the Citation Checker (#65).
  - **Decided (lead, 2026-12-03):** Keep the cap at the permitted maximum. Note the example's figure (§12.4).
- **Q33. Employer contributions in adjusted income.** [S112 s.228ZA(4)(d)(ii)] deducts contributions paid "by or on behalf of the individual" under registered schemes; the spec follows [S113 Step 4] in excluding employer contributions from that deduction (§15.2). The statute's own words are wider. Confirm against the statute's definitions or the manual. Found by the Citation Checker (#65).
  - **Decided (lead, 2026-12-03):** Follow the manual [S113 Step 4]. The Verifier reads s.228ZA's definitions (§15.2).
- **Q34. Disqualifying pension credit.** §3.4's gloss (a credit from a pension already in payment) was not confirmed in [S48] or [S49]. Not modelled. Found by the Citation Checker (#65).
  - **Decided (lead, 2026-12-03):** Not modelled; listed in §10 (§3.4).
- **Q35. ISA tax treatment.** [S66] says only that ISA savings are tax-free; the statutory basis (the ISA Regulations 1998 and the income tax and CGT exemptions) was not read. Confirm. Found by the Citation Checker (#65).
  - **Decided (lead, 2026-12-03):** Confirmed. Add the statutory basis if the citation can be fetched; otherwise note it (§13.1).
- **Q36. Commuting a bridging pension.** The pack commutes only the main pension, so its largest DB lump sum is never more than *fg* (§12.4). Para 2C [S49] does not stop a scheme letting the member commute the bridging part too, so the law would allow more where the scheme does: up to 20*f*(*g* + *b*) / (20 + 3*f*) when that is above *fg*. Should the pack offer that, with the scheme's factor for the bridging part? Raised in review of #242.
- **Q37. A Scottish taxpayer's gains and relief at source.** TCGA s.1J(6) has a Scottish taxpayer's gains rate test applied as if they were not one [S101 s.1J(6)], and HMRC's manual applies s.192(4)'s extension of the basic rate band under that assumption [S104]. Does the extension apply to their gains when, for income, it is the uncertain reading of Q5? Found with the Verifier's finding D5 (#243).
  - **Decided (lead, 2026-12-04):** treated as Q5 is, so one run stays consistent: the pack extends the UK basic rate band for a Scottish taxpayer's gains by the whole contribution, and the warning `uk.scottish_relief_extension_unsettled` covers a change in their capital gains tax (§5.2, §14.1).
- **Q38. Does "the higher rate" in s.192(4) include the savings higher rate and the dividend upper rate?** On a literal reading, s.192(4) is triggered only by income charged at the higher rate or the additional rate [S59 s.192(4); S136 s.6(1)], so a taxpayer whose only income above the basic rate limit is savings or dividends would get no extension. HMRC's Self Assessment calculation was not checked. Found with the Verifier's finding D5 (#243).
  - **Decided (lead, 2026-12-04):** a deliberately generous reading: the pack extends the limits for everyone who pays in at source, whatever kind of income would be above them (§5.2).

---

## 10. What it doesn't model

The pack lists these on the Figures screen and in reports (docs/07 §15.3). Each names where the rule is. The items in docs/07 §15.3's "both packs" list (payroll taxes in working years, joint accounts entered as two, part-year residence, two countries' tax, stub years, flows at period start, fixed life expectancy, events without probabilities, dependants in tax and benefits, property values and borrowing, debt interest and gifts, inherited pensions, a partner joining or leaving) apply too and aren't repeated.

**Time and residence**
- The 1–5 April overlap: the tax year is modelled as April to March (§1).
- Days: ages and State Pension age resolve to months (§1, §11.2, §9 Q11, Q22).
- Access by whole period: a pension or a Lifetime ISA opens from the first tax year that starts on or after the birthday, up to a year after the law allows it (§1).
- Part-year Scottish or Welsh status, and a different status for two people in one household (§2.2, §8 S8).

**Income tax**
- Gift Aid (it would extend the bands and reduce adjusted net income like relief at source).
- Blind Person's Allowance, and Married Couple's Allowance for those born before 6 April 1935 [S33].
- The property allowance, the finance-cost reduction on residential lets, property losses and Rent a Room (§16.4).
- Accumulation units and notional distributions in a general investment account: the user enters the yield the account pays or reports (§14.2).
- The Pension Tax Allowance, unless enacted (§2.10, §9 Q13).
- The allocation of the personal allowance and other allowances that gives the least tax in 2026/27 (ITA 2007 s.25(2)): the pack uses a fixed order, non-savings and non-dividend income, then savings, then dividends (§2.8, §9 Q12).
- From 2027/28, the least-tax allocation among property, savings and dividends once non-property NSND has taken what it can (s.25(3A); §2.11 step 5): the pack keeps the fixed order, property, then savings, then dividends (§9 Q12; Orchestrator ruling on #107).
- Marriage Allowance's test of the receiver is stricter than s.55B(2)(b): the pack requires all taxable income, nil-rate savings and dividends included, to be within the basic rate limit (in Scotland, non-savings income also below the Scottish higher rate), where the statute allows savings at the savings nil rate and dividends at the dividend nil rate above it (§16.3, §9 Q29b; Orchestrator ruling on #107). The election is also applied only in a year it does not raise the couple's tax.
- Marriage Allowance's "would cost more" test ignores the capital gains tax effect: the election cuts the giver's allowance by up to £1,260, which can shift that much of their gains from 18% to 24% (§16.3, §14.1).
- Scottish bands for 2027/28 and later, which are not published: the pack holds the higher, advanced and top limits flat and indexes the rest (§2.7, §9 Q4).

**National Insurance**
- All of it (§17), so salary sacrifice shows no saving on it; and the salary sacrifice limit from 2029-30 (§15.6).

**Pensions: access and allowances**
- How far a price-linked annuity can fall is one setting per pension account, `annuity_fall`, not one per annuity: **all the annuities bought from an account share it**, so two price-linked annuities from one pot can't differ (Orchestrator ruling on #175; per-annuity facts would need `AnnuityEvent.pack`, a contract change under R22). With it not entered, a price-linked annuity is taken to trigger the MPAA, and the pack says so (`uk.annuity_fall_not_entered`; §3.6; Orchestrator ruling on #175). The intended English, since a warning shows its code today (gap 34): "How far a price-linked annuity from {account} can fall was not entered, so buying it was taken to start the money purchase annual allowance."
- Protected pension ages, uniformed services schemes and ill-health early access (§3.1).
- Protections of the LSA and LSDBA, enhancement factors, and pre-2006 lump sum rights (§3.3).
- Transitional tax-free amount certificates, and the 100% LSDBA reduction for a serious ill-health lump sum taken under 75 before 6 April 2024 (§3.3; FA 2024 Sch 9 paras 127, 128(6)(a)(i), 129(1)).
- The PCLS timing window; PAYE emergency coding of a first withdrawal (§3.4, §3.5).
- Scheme pensions from small schemes, capped drawdown, short-term annuities, stand-alone lump sums, trivial commutation and small-pot lump sums (§3.7).
- Disqualifying pension credits and pension sharing on divorce (§3.4, §12.4, §9 Q34).

**Pensions: contributions**
- The Low Earner's Pension Payment (§5.3, §9 Q17).
- Carry-forward of unused annual allowance; contributions above the allowance raise a warning that names it (§15.4).
- The annual allowance charge itself, and Scheme Pays (§15.5).
- DB pension input amounts in the annual allowance test (§15.5).

**Defined benefit schemes**
- Scheme rules are the user's: accrual, revaluation and indexation above the statutory minimum, early and late retirement factors, commutation factors (§12.1).
- A "statutory minimum" choice for DB revaluation and indexation: the user enters the rates (§12.2, §12.3, §9 Q24).
- Capped or floored growth on a Monte Carlo path, unless the seam adds it (§8 S9).
- DB transfers out (docs/07 §15.3), DB surplus payments (§12.7), and the Pension Protection Fund.

**State Pension**
- The pre-2016 State Pension beyond an amount the user enters (§11.6).
- The starting amount computed from a record; the user enters a forecast or qualifying years (§11.1, §11.5).
- Arrears instead of the deferral increase; no deferral credit while on certain benefits (§11.3).
- Earnings growth in uprating. The triple lock and the Adjusted Triple Lock are not law and are not offered; uprating is prices (CPI) by default (§11.4, §9 Q23).
- Inheriting State Pension: additional State Pension, half a protected payment, deferred extra State Pension or lump sums, and the married woman's reduced-rate election (§11.7).
- Pension Credit and other benefits.

**ISAs**
- Flexible ISAs and Junior ISAs (§13.1, docs/07 §5.8).
- A first home bought with Lifetime ISA money, unless the seam adds a hook (§13.3, §8 S11).
- The First Time Buyer ISA, unless enacted (§13.3).
- The continuing-account phase of an ISA after death and the time limits on the additional permitted subscription (§6.3).

**Capital gains tax**
- Partial private residence relief (lettings, absences, grounds over 5,000 m², business use, more than one home) (§14.3).
- Share matching rules other than average cost over the account (§14.2, §9 Q26).
- Losses brought forward are set against higher-rate gains first, as the exempt amount is; no source read says so (§14.1).
- Losses are carried forward but not carried back, and a deceased person's lapse (§14.1).
- After a death, a property that is not the main home keeps one cost basis for the whole property, so the survivor's inherited share is not at market value; a later sale's gain is overstated. The pack raises `uk.property_basis_at_death_not_split` (§14.2, §8 S12).
- Business asset disposal relief, investors' relief and Founders' relief (§14.1).
- The 60-day reporting rule for property (§14.3).

**Death and estates**
- Inheritance tax: on pensions from 6 April 2027, and on ISAs and everything else (§6.2, §6.3, docs/07 §15.3).
- The special lump sum death benefits charge (§6.2).
- A lump sum death benefit from an inherited DC pension, with its test against the deceased's LSDBA (§6.2): the pack offers no lump sum option at 1.0 and passes every inherited DC pension on as beneficiary's drawdown, which has no LSDBA test and is tax-free or taxable by the deceased's age at death (§6.2, §6.4, §8 S6; Orchestrator ruling on #122).

---

## 24. Default returns for every allocation tier (#614)

Issue #614. The lead ruled on 2026-12-21, in the review of #613, that every tier in every pack gets a default return with a stated basis, and that the user can change it. A new household should then project, and run Monte Carlo, as soon as it has an account, with no assumption to type in first. This section gives those defaults for the UK pack, as the lead decided on 2026-12-21 (Q39–Q44 below). It replaces §21.5 and §21.6 decisions 1 and 3 (#614) for the fields it covers. The US pack's counterpart is us.md §22.

Researched 2026-12-21 by the Rule Researcher. **Decided by the lead, 2026-12-21** (§24.7).

**What this section is, and is not.**
- Every figure below is an **assumption, not advice and not a forecast** (R17). The form shows it as an assumption, with its basis, and the user can change it. RetireCraft doesn't say that any tier, mix or figure is right for a household.
- Where a figure is **the app's own working** from published figures, this section says so and shows the working, so that the Verifier and the Citation Checker can repeat it (R21). No figure is chosen by whoever writes the code.
- It is placed at the end of the file, after §10, so that it does not clash with other open work. Its source ids continue §0's list (S171 and S172), and its questions continue §9's (Q39–Q44).

### 24.1 What a tier is, and the mix this section assumes
- **The code defines no mix.** `Tier` (`crates/core/src/model/assumptions.rs`) names five tiers: `very_conservative`, `conservative`, `moderate`, `aggressive` and `very_aggressive`. Each has a return, a volatility, and a correlation with the others. Nothing says what a tier holds. The only mix in the code is the back-test's `stock_share`: the caller gives each tier's share in stocks, the rest is in bonds, and the mix is rebalanced every year (`historical::blend`; the `backtest` op in `crates/ops/src/analysis.rs`).
- **Mix (decided 2026-12-21, Q39).** Each tier's share in equities, with the rest in the non-equity assets of §24.3:

  | Tier | Share in equities |
  |---|---|
  | `very_conservative` | 0% |
  | `conservative` | 30% |
  | `moderate` | 60% |
  | `aggressive` | 80% |
  | `very_aggressive` | 100% |

  - `moderate` at 60% is the FCA review's base portfolio, which the decided 5% rests on [S146 §2] (§21.4). So the decided figure stays as it is.
  - `very_conservative` at 0% holds no equities. That matches the US pack's proposal of a Treasury rate for this tier (us.md §20.3, #613).
  - The alternative is even steps of 20/40/60/80/100. Its figures are in §24.6.
- The mix is used only to work out the defaults below. It is not stored, and the app doesn't tell the user what to hold.

### 24.2 Sources

| Id | Document | URL | Updated |
|---|---|---|---|
| S146 | (in §0) FCA Economics Department and PwC, "Rates of return for FCA prescribed projections". Read again for this section: §2 Executive Summary, Table 1 "Summary of projected annual returns" and the base portfolio (pp. 11–12), and §5, nominal UK government bonds (p. 38) | https://www.fca.org.uk/publication/research/rates-return-fca-prescribed-projections.pdf | September 2017; re-read 2026-12-21 for #614 |
| S171 | Jordà-Schularick-Taylor Macrohistory Database, release 6: file `JSTdatasetR6.xlsx`, rows `iso` = GBR and USA, columns `year`, `eq_tr` (equity total return), `bond_tr` (government bond total return) and `cpi`; and the database page, with its terms of use, licence and the citations it requires | https://www.macrohistory.net/database/ (file: https://www.macrohistory.net/app/download/9834512569/JSTdatasetR6.xlsx) | release 6 (2022); data to 2020; read 2026-12-21 for #614 |
| S172 | Chen, Elsherbiny, Duque Gabriel, Jordà, Kim, Schularick and Taylor, "Documentation on the JST Database Update 2016-2020": §2.2 (bond returns) and §2.3 (equity returns) | https://www.macrohistory.net/app/download/9918957869/JST_RORE_Documentation_R6.pdf | July 2022; read 2026-12-21 for #614 |

- **What S171 is.** An academic dataset, free to download, built by university and central bank economists from historical sources, statistical offices and central banks [S171]. Its returns are yearly, nominal and in local currency [S171]. The government bond series target a maturity of about 10 years [S172 §2.2]. The UK equity series is UK equities.
- **Attribution that S171's terms ask for.** Data on rates of return is to be cited as: Òscar Jordà, Katharina Knoll, Dmitry Kuvshinov, Moritz Schularick and Alan M. Taylor, 2019, "The Rate of Return on Everything, 1870–2015", *Quarterly Journal of Economics* 134(3), 1225–1298. The database as a whole is to be cited as: Òscar Jordà, Moritz Schularick and Alan M. Taylor, 2017, "Macrofinancial History and the New Business Cycle Facts", *NBER Macroeconomics Annual 2016*, volume 31. The paper itself was not read.
- **Licence.** S171 is under Creative Commons Attribution-NonCommercial-ShareAlike 4.0 [S171], which is not on standards/licences.md. The app would ship six figures worked out from the series for this pack (five volatilities and a correlation), not the series. Q44 asks the lead about this.
- **Not used, and why.**
  - The Bank of England's "A millennium of macroeconomic data" (version 3.1) was downloaded. It has share price indices and bond yields, but no total returns, and it ends in 2016. Building total returns from it would add more of our own working, so S171 is used instead.
  - The OBR's long-term assumptions page (S164) returned HTTP 403 on 2026-12-21. So no OBR long-term gilt rate was checked as an up-to-date bond rate (Q40).
  - FRC AS TM1 [S148] is still used only as context (§21.6 decision 1), for the reason in Q40.

### 24.3 Mean return: the working (the app's own working, from S146)
- **The figures.** The FCA review gives central nominal estimates for each asset class, for its 10 to 15 year horizon [S146 Table 1, pp. 11–12; §1 on the horizon]. They are medians (§21.4):

  | Asset class | Nominal midpoint [S146 Table 1] | Share of the base portfolio [S146 p. 12] |
  |---|---|---|
  | Equities | 6.50% | 60% |
  | Government bonds | 2.00% | 20% |
  | Corporate bonds | 2.80% | 10% |
  | Property | 5.50% | 7% |
  | Cash and money markets | 1.50% | 3% |

- **Check against the decided 5%.** 0.60 × 6.50 + 0.20 × 2.00 + 0.10 × 2.80 + 0.07 × 5.50 + 0.03 × 1.50 = **5.01%**. The review puts its central estimate at 5% [S146 p. 12], and the FCA's intermediate rate is 5% [S143 2.3R].
- **The non-equity part.** A tier's non-equity share holds what the base portfolio holds beside equities, in the same proportions (20 : 10 : 7 : 3). Its rate is (0.20 × 2.00 + 0.10 × 2.80 + 0.07 × 5.50 + 0.03 × 1.50) / 0.40 = 1.11 / 0.40 = **2.775%**.
- **A tier's return** = *e* × 6.50% + (1 − *e*) × 2.775%, where *e* is its share in equities (§24.1). It is rounded to one decimal place.

  | Tier | *e* | Working | Unrounded | Default |
  |---|---|---|---|---|
  | `very_conservative` | 0.0 | 2.775 | 2.775% | **2.8%** |
  | `conservative` | 0.3 | 1.950 + 1.9425 | 3.893% | **3.9%** |
  | `moderate` | 0.6 | 3.900 + 1.110 | 5.010% | **5.0%** (unchanged, §21.3) |
  | `aggressive` | 0.8 | 5.200 + 0.555 | 5.755% | **5.8%** |
  | `very_aggressive` | 1.0 | 6.500 | 6.500% | **6.5%** |

- **What the figures are.** Nominal and before charges, as the FCA rates are (§21.4). They are medians over 10 to 15 years, in the FCA review's view of 2017 [S146 §1]. The review was written when 10-year gilts yielded 1.30% (end of December 2016) [S146 p. 38]. Q40 asks whether that age matters.

### 24.4 Volatility: the working (the app's own working, from S171)
- **The data.** UK `eq_tr` and `bond_tr` for 1871 to 2020, 150 years [S171].
- **A tier's yearly return** in year *y* is *e* × equities(*y*) + (1 − *e*) × bonds(*y*). This is the same yearly-rebalanced blend that the back-test uses (`historical::blend`).
- **A tier's volatility** is the sample standard deviation (dividing by *n* − 1) of its 150 yearly returns. It is rounded to one decimal place.
- **The asset classes, 1871–2020** [S171]. These are shown for the working only. No mean below is used as a default.

  | Series | Arithmetic mean | Standard deviation | Geometric mean |
  |---|---|---|---|
  | UK equities, total return | 10.00% | 19.29% | 8.51% |
  | UK government bonds, total return | 5.32% | 10.43% | 4.84% |

  The correlation of the two yearly series is **0.474**.

- **The tiers:**

  | Tier | *e* | Standard deviation, unrounded | Default |
  |---|---|---|---|
  | `very_conservative` | 0.0 | 10.426% | **10.4%** |
  | `conservative` | 0.3 | 11.260% | **11.3%** |
  | `moderate` | 0.6 | 14.040% | **14.0%** |
  | `aggressive` | 0.8 | 16.524% | **16.5%** |
  | `very_aggressive` | 1.0 | 19.292% | **19.3%** |

- **What the figures are, and where they don't match.**
  - They are the spread of **nominal yearly** returns in the UK's history. They include the inflation of the 1970s, and they are not a forecast.
  - The equity series is UK equities only. The FCA review's base portfolio holds 35% of the portfolio in overseas equities and 25% in UK equities [S146 §2].
  - The bond series is government bonds of about 10 years [S172 §2.2]. In §24.3 the non-equity part also holds corporate bonds, property and cash, whose spread is different. No source read gives a history of that blend, so government bonds stand in for it.
  - They are not on TM1's basis (monthly returns over 5 years, net of charges [S148 C.2.8, C.2.9]).
  - With the shorter window 1950–2020, every tier's volatility is higher: 12.3% for `very_conservative`, 18.1% for `moderate` and 25.5% for `very_aggressive` [S171]. The whole record is proposed (Q41).

### 24.5 Correlation: the working (the app's own working, from S171)
- **What the model takes.** `Assumptions::correlation` is one value for every pair of tiers (`Correlation::Uniform`), or a full 5 × 5 matrix (docs/07 §7.5). A pack's default, `DefaultAssumptions::correlation` (`crates/core/src/figures.rs`), holds **one value**. So a default can only be uniform unless the seam changes (R22; Q42).
- **What history gives.** The correlations between the tiers' yearly returns, 1871–2020, for the proposed mix [S171]:

  | | VC (0%) | C (30%) | M (60%) | A (80%) | VA (100%) |
  |---|---|---|---|---|---|
  | VC (0%) | 1 | 0.892 | 0.688 | 0.569 | 0.474 |
  | C (30%) | 0.892 | 1 | 0.942 | 0.879 | 0.821 |
  | M (60%) | 0.688 | 0.942 | 1 | 0.988 | 0.965 |
  | A (80%) | 0.569 | 0.879 | 0.988 | 1 | 0.994 |
  | VA (100%) | 0.474 | 0.821 | 0.965 | 0.994 | 1 |

- **Default: 0.82**, the mean of the ten correlations above the diagonal (0.8212), rounded to two places.
- **What one value can't hold.** History gives 0.94 to 0.99 for neighbouring tiers and 0.47 for the two ends. At 0.82, a household with money only in the two end tiers gets less benefit from the mix than history shows, and a household in two neighbouring tiers gets more. The correlation matters only when a household has accounts in more than one tier.
- **It can be used as it stands.** A uniform correlation of 0.82 is a valid correlation matrix for five tiers, and the history matrix above is too (positive semi-definite; `returns::cholesky` accepts both).

### 24.6 Defaults
Every row is an assumption, not advice (R17). The form shows each figure as an assumption, with its basis, and the user can change it.

| Field | Default | Basis | What it represents | Status |
|---|---|---|---|---|
| `returns.very_conservative` | **2.8%** | the app's own working (§24.3) from the FCA review's asset-class figures [S146 Table 1] | nominal, before charges; a median over 10 to 15 years, as of 2017; no equities | decided 2026-12-21 (#614) |
| `returns.conservative` | **3.9%** | the same (§24.3) | the same; 30% in equities | decided 2026-12-21 (#614) |
| `returns.moderate` | **5.0%** | the FCA's intermediate rate [S143 2.3R], decided in §21.6. §24.3 reproduces it (5.01%) | the same; 60% in equities | decided (§21.6); the figure doesn't change; decided 2026-12-21 (#614) for the tier mix |
| `returns.aggressive` | **5.8%** | the same (§24.3) | the same; 80% in equities | decided 2026-12-21 (#614) |
| `returns.very_aggressive` | **6.5%** | the FCA review's nominal equity midpoint [S146 Table 1] | the same; all equities | decided 2026-12-21 (#614) |
| `volatility.very_conservative` | **10.4%** | the app's own working (§24.4) from UK history, 1871–2020 [S171] | standard deviation of nominal yearly returns: UK government bonds | decided 2026-12-21 (#614) |
| `volatility.conservative` | **11.3%** | the same (§24.4) | the same, for 30% UK equities and 70% bonds, rebalanced yearly | decided 2026-12-21 (#614) |
| `volatility.moderate` | **14.0%** | the same (§24.4) | the same, for 60% / 40% | decided 2026-12-21 (#614) |
| `volatility.aggressive` | **16.5%** | the same (§24.4) | the same, for 80% / 20% | decided 2026-12-21 (#614) |
| `volatility.very_aggressive` | **19.3%** | the same (§24.4) | the same: UK equities | decided 2026-12-21 (#614) |
| `correlation` | **0.82** | the app's own working (§24.5) from UK history, 1871–2020 [S171] | the mean correlation between the five tiers' yearly returns | decided 2026-12-21 (#614) |

**The alternative mix (20/40/60/80/100), for Q39.** Only the two lowest tiers change. `very_conservative` (20% in equities): 1.30 + 2.22 = 3.52%, so **3.5%**, with a volatility of **10.7%**. `conservative` (40%): 2.60 + 1.665 = 4.265%, so **4.3%**, with **12.0%**. The correlation becomes **0.91** (0.9121), since the tiers are closer together.

**What Monte Carlo then shows.** `returns` is read as the arithmetic mean μ, and `LogNormal` keeps that mean (docs/07 §7.5). So the median path grows at less than the figure entered, by about half the variance. With the defaults above, the median rates are 2.3%, 3.3%, 4.1%, 4.5% and 4.8% (from `very_conservative` to `very_aggressive`). The figures in §24.3 are medians in the FCA's view [S146 §1], so this is cautious. The lead accepted the same effect for the 5% in 2026-12-06 (§21.4). Q43 asks whether it still stands now that the spread is larger. The deterministic line is not affected: a plan with cited return defaults uses `Arithmetic` (§21.6 decision 4).

### 24.7 Questions for the lead, and the rulings (§9 style; they continue §9's numbering)
- **Q39. The mix behind each tier (§24.1).** No source and no code says what a tier holds, and every figure here needs a mix.
  - **Recommendation:** equities at 0%, 30%, 60%, 80% and 100%. `moderate` stays on the FCA's base portfolio, so its 5% doesn't move, and `very_conservative` holds no equities, as the US Treasury-rate tier does (us.md §22.1).
  - **Alternative:** even steps of 20/40/60/80/100 (§24.6). The two packs should use the same mix.
  - The mix appears only in this file. It is never shown as what a household should hold (R17).
  - **Decided (lead, 2026-12-21):** equities at 0%, 30%, 60%, 80% and 100%, from very conservative to very aggressive, in both packs.
- **Q40. The source of the returns (§24.3).**
  - **Recommendation:** the FCA review's asset-class figures [S146 Table 1], combined in each tier's mix. They are from the same review as the decided 5%, they reproduce it, and they come from a review the regulator commissioned and published, by its Economics Department with PwC.
  - **Caveat:** they date from 2017, when 10-year gilts yielded 1.30% [S146 p. 38]. They put government bonds at 2.0%, against the US Trustees' 4.7% (us.md §22.3), which makes the UK tiers lower than the US ones (us.md §22.7). The FCA has not changed the 2.3R rates since 2014 [S145]. The yearly figures procedure checks for a newer FCA review (R4).
  - **Considered and not proposed:** (a) the FCA's lower and higher rates (2% and 8%) for the end tiers: they are a spread around one product, not risk tiers (§21.4). (b) The FRC's TM1 rates by volatility group [S148 C.2.11]. Placed by their historical volatility (§24.4), `moderate` (14.0%) would fall in group 3 at 6%, which disagrees with the decided 5%, and TM1's volatility is on a different basis [S148 C.2.8, C.2.9].
  - **Decided (lead, 2026-12-21):** the FCA review's asset-class figures [S146 Table 1] in each tier's mix: 2.8, 3.9, 5.0 (unchanged), 5.8 and 6.5%. A newer UK source is looked for at the yearly figures review (R4).
- **Q41. The source of the volatilities (§24.4).** No official UK source gives a volatility (§21.5).
  - **Recommendation:** the spread of UK history, 1871–2020, from the academic JST dataset [S171], in each tier's mix. The same dataset gives the US pack's figures, so the two packs are worked out in the same way.
  - **Alternative:** a shorter window, such as 1950–2020, which gives higher figures (§24.4).
  - **Caveat:** UK equities only, and government bonds stand in for the whole non-equity part (§24.4).
  - **Decided (lead, 2026-12-21):** the JST dataset over the whole record (1871–2020) [S171], with JST's attribution: 10.4, 11.3, 14.0, 16.5 and 19.3%.
- **Q42. The correlation (§24.5).**
  - **Recommendation:** 0.82, as one value for every pair, which is what the pack's default can hold today.
  - **Alternative:** the history matrix in §24.5 as the default. That would need a contract-change issue for `DefaultAssumptions::correlation` (R22). The file can already hold a matrix, so a user can enter one.
  - Not proposed: 0.474, the correlation of equities with bonds. It is right only for the two end tiers and understates every other pair.
  - **Decided (lead, 2026-12-21):** a single correlation of 0.82, because a matrix would need a contract change (R22).
- **Q43. Mean or median (§24.6).** The FCA figures are medians [S146 §1], and the model reads `returns` as a mean, so with these volatilities the Monte Carlo median is 0.5 to 1.7 points below each figure.
  - **Recommendation:** keep the figures as cited. The lead accepted this for the 5% on 2026-12-06 (§21.4). It is cautious, and each figure can be checked against its source as it stands.
  - **Alternative:** convert each median to the mean whose `LogNormal` median it is. That would give 3.3%, 4.5%, 5.9%, 7.0% and 8.2%, which are figures of ours and not the FCA's.
  - **Decided (lead, 2026-12-21):** keep the figures as cited, medians read as means (the lead accepted this for the 5% on 2026-12-06).
- **Q44. The JST data's licence (§24.2).** S171 is under CC BY-NC-SA 4.0, which is not on standards/licences.md. The app would not ship the dataset, only figures worked out from it: five volatilities and a correlation for each pack, twelve in all, from the UK and US series. docs/07 §7.5 keeps historical data out of 1.0 for licence reasons, but that is about shipping the series.
  - **Recommendation:** treat these figures as statistics cited from the dataset, with the attribution its terms ask for (§24.2) in this file and beside the source note. Ask storytold to confirm if the lead wants certainty, as for the OGL (docs/07 §19 q11).
  - **If not accepted:** the volatilities and the correlation would have no default, and Monte Carlo would wait for them as it does today (§21.6 decision 3). The returns would not be affected.
  - **Decided (lead, 2026-12-21):** the JST data is attributed, and the figures can go to testers. Agreement on the data's use is needed before the launcher release, not before testing. If it is refused, the volatility and correlation defaults come out and Monte Carlo waits for the user's figures.

**Implemented** in #614: the figures are in the UK pack's defaults (`crates/juris-uk/src/defaults.rs`) with this section as their source, under the yearly figures procedure (R4), as a first shipment, so no `revision` is raised. docs/07 §11.8 ("Default assumptions") and §19 q12 now say every tier has a default with a stated basis.
