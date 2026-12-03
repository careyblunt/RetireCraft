# UK rule spec: citation check record

Issue #65. Citation Checker pass (docs/07 §16.2) over `docs/rules/uk.md`, run on 2026-12-02 and 2026-12-03. Every source S1 to S126 in uk.md §0 was opened by the checker (via WebFetch, and for statutes also the page's `/data.xml`). Nothing is taken from memory, and no commercial source was used. The checker did not trust uk.md's wording.

Limits of the method. HMRC manual pages and some statute pages were read through a text summariser that returns close paraphrase, not always verbatim. Statutory formulas printed as images (S76 s.3(2), S112 s.228ZA(1), S114 s.227B) were compared with the XML (MathML) of the same page, not with a rendered image; the checkers did not view the image files themselves. A Verifier who wants the printed image should open those three pages.

## Summary

- Sources: 126. Fetched: 126. NOT FETCHED: 0.
- Claims checked: about 380 individual claims came back OK (the section records below give the per-claim lines; the count is the checkers' own tally and is approximate).
- MISMATCH: 9, all fixed in uk.md (list below). None changes a figure or a rule's outcome.
- UNCLEAR: 4, all added to uk.md §9 as Q32 to Q35.
- NOT FETCHED: 0.

## MISMATCHes fixed in uk.md

1. §0 table, S19 row: s.6 does not insert ITA 2007 s.11CB; Schedule 1 does. Corrected.
2. §2.3 (s.25(3A)): S11 does show the s.6(8) commencement, in its note F4. Corrected.
3. §3.3 "What uses the LSDBA": the s.216 exclusion is in S62 and S64, not S40 or S41; S41's actual exclusion (rights crystallised before 6 April 2024) added.
4. §5 relief methods: S57 does say something about which schemes use which method. Corrected, conclusion unchanged.
5. §11 protected payment: CPI uprating is in S71, not S81. Citation corrected.
6. §11 inheritance exceptions: the marriage-before-2016 condition does not apply to the deferral extra (S82). Corrected.
7. §12.4 access age: the 2028 rise for DB schemes is in S36 s.279(1)(a), not S37. Citation added.
8. §15.3 default chargeable amount: S54 tests against the available annual allowance (with carry-forward), not the bare allowance. Corrected.
9. §15.6 (S119): new SSCBA s.4(6A) to (6E), and the £2,000 limit is in ss.1(4) and 2(4). Corrected.

## UNCLEAR items, added to uk.md §9

- Q32: S49 example 8 (PCLS above the allowance): £3,750 versus £5,000.
- Q33: S112 s.228ZA(4)(d)(ii) "on behalf of" versus the exclusion of employer contributions taken from S113 Step 4.
- Q34: the "disqualifying pension credit" gloss was not confirmed in S48 or S49.
- Q35: S66 supports ISA tax-freedom only in general terms; the statutory basis was not read.

## Dagger (†) verdicts, for the lead's reading

| Item | Verdict | Note |
|---|---|---|
| §2.5 Personal allowance and its taper | OK | £12,570, taper over £100,000 at one-half, round up to £1, freeze to 2030-31, s.57 £10 rounding and the £100,000 limit not indexed all match S12 to S15, S22, S24, S25, S33. |
| §3.1 Normal minimum pension age | OK | 55 and 57 from 6 April 2028 in S36 and S37; protected pension age wording matches S38. |
| §3.3 LSA and LSDBA | OK after fix | Amounts £268,275 and £1,073,100, per-person and transitional rules verified. Mismatch 3 fixed. |
| §3.4 PCLS | OK | One-third, permitted maximum, timing and tax verified. Q32 and Q34 raised. |
| §3.5 UFPLS vs flexi-access drawdown | OK | |
| §3.6 Annuity purchase from a DC pot | OK | |
| §3.7 MPAA and triggers | OK | S54 to S56 confirm £10,000, triggers, non-triggers, no carry-forward. |
| §6 On death, before and after 75 | OK | Two-year rule ends for payments on or after 28 October 2026 in S63 to S65; S61 still describes it (Q8 stands). S32 measures 1.17, 1.18 and S23 ss.66 to 71 confirmed. |
| §11.2 State Pension age | OK | Every band and date matches S74; S75 amendments confirmed; S84 shows no review outcome. |
| §11.3 Source discrepancy (S80 £13.99) | OK | S80 says £13.99 and £27.99; the statute gives £13.94 and £27.88, as uk.md says. |
| §12.3 Indexation in payment | OK | S89. |
| §12.4 DB commutation | OK after fix | Formulas (paras 2A to 2C, examples 1, 4, 7) verified. Mismatch 7 fixed; Q32 raised. |
| §13.2 Cash ISA limit from April 2027 | OK | S96, S97, S98; the reading that revocation prevents SI 2026/1018 operating is the spec's inference (Q25). |
| §13.3 Lifetime ISA | OK | S92 to S95. |
| §14.1 Rates and annual exempt amount | OK | S99 to S103, S105, S125. |
| §14.3 Property sales | OK | S108 to S110. |
| §15.2 The annual allowance | OK, one UNCLEAR | S111, S112, S113, S117 agree; Q33 raised. |
| §15.3 MPAA test in full (source conflict) | OK after fix | The S54 conflict (alternative annual allowance £30,000 or less, examples at £40,000) is real. Mismatch 8 fixed. |
| §16.3 Marriage Allowance | OK | S120, S121. The s.55C(1)(d) XML supports the spec's reading in Q29(b), which stays open as a legal question. |

## Notes with no change made

- S9: the link text of note C20 on the page reads "Finance Act 2025 s. 9(2)" while the note text says Finance Act 2026; a typo on the source page.
- S25 prints "over" in lower case; immaterial.
- S35 also uses £13,037 as the start of a withdrawal range, so the contrast with S33 drawn in Q14 is only partly right.
- uk.md calls S32 measure 1.17 "retrospective"; the measure says payments from 6 April 2024, so the word is the spec's gloss.
- The Scottish 20% and no-claim points near §2.9 are cited to "S35; S32 1.4; S33" but come from S35 only.
- S85: "within ITEPA 2003 Part 9" is not visible in the section text read; nothing contradicts it.
- S116 does not contain £3,600; uk.md derives it from £2,880 and says so.
- uk.md's Scottish-taxpayer reading of FA 2004 s.192(4) is the spec's own inference (Q5).
- S84 does not carry the 24 October 2025 close date; S126 does.

## Records by source

Each block below is the record written by the checker who read those sources. "Claims checked" cites uk.md line numbers as they stood before the fixes above.


### Sources S1 to S15

#### Citation check record: S1 to S15 (issue #65), checked 2026-12-02

Method: each source fetched from legislation.gov.uk as `/data.xml` (WebFetch, small summariser; verbatim of key passages requested). S9 and S11 additionally fetched as the HTML page to read the editorial-note labels. No formula images are involved for S1-S15 (no printed-image formulas), so no image comparison was needed.

| Source | Fetched | URL(s) fetched | Claims checked and result |
|---|---|---|---|
| S1 s.4 | yes | .../ukpga/2007/3/section/4/data.xml | line 162: tax year 6 Apr to 5 Apr; "tax year 2026-27" = year beginning 6 Apr 2026, s.4(3)-(4) - OK |
| S2 s.10 | yes | .../section/10/data.xml | line 232: BRL £37,700 s.10(5) - OK. line 233: HRL = 2 x PA + s.35(2) limit, s.10(5A); (5B) Treasury order - OK. line 244, 310 - OK |
| S3 s.11A | yes | .../section/11A/data.xml | line 247, 279, 417: Scottish rates on non-savings income of a Scottish taxpayer (s.11A(1A)); s.16 decides which part is savings (s.11A(6)) - OK |
| S4 s.12 | yes | .../section/12/data.xml | line 238: limit £5,000 s.12(3); modification note confirms £5,000 for 2026-27 to 2030-31 (FA 2026 s.9(1)) - OK. line 273: s.12(1),(3) - OK. line 312 - OK |
| S5 s.12A | yes | .../section/12A/data.xml | line 274: next £A of savings above starting-rate limit at savings nil rate, s.12A(3)-(4) - OK |
| S6 s.12B | yes | .../section/12B/data.xml (twice) | line 239, 274: £1,000 / £500 / nil, s.12B(4)/(3)/(2) - OK. line 274, 276, 853: s.12B(8) counts income that would be at higher/additional rate but for a nil rate - OK. line 281: s.12B(8)(a)(iv),(b)(iv) Scottish classified as if not Scottish - OK (text: "if the individual were not a Scottish taxpayer or Welsh taxpayer"). line 313: Treasury may substitute by regulations s.12B(5) - OK |
| S7 s.13A | yes | .../section/13A/data.xml | line 240, 275, 314: first £500 at dividend nil rate, s.13A(2) - OK |
| S8 s.16 | yes | .../section/16/data.xml | line 269: s.16(3)-(5) savings/dividends highest, dividends above savings - OK; s.16(2) all purposes except life-insurance top slicing (ITTOIA ss.535-537) - OK. line 279: s.16(1)(za) - OK |
| S9 s.21 | yes | .../section/21/data.xml and HTML page | line 238/312: note C20 = s.21 excluded for 2026-27 to 2030-31 by FA 2026 s.9(2) - OK (label C20 confirmed). line 309: s.21(3) rounds up to £100 - OK. line 312: s.21(3A) rounds up to £10 - OK |
| S10 s.23 | yes | .../section/23/data.xml | line 193-200: seven steps, step contents, s.24/s.26/s.30 references - OK. (The page's version dating was unclear in the summary; the Step 1-7 text matches the spec.) |
| S11 s.25 | yes | .../section/25/data.xml and HTML page | line 202, 859: s.25(2) greatest reduction - OK. s.25(4) only so far as sufficient income - OK. s.25(3A) non-property/savings/dividend first, inserted for 2027-28 onward by FA 2026 s.6(6),(8) - OK on substance. line 202 clause "which S11 itself does not show" - MISMATCH (see below). line 325 - OK |
| S12 s.35 | yes | .../section/35/data.xml | line 16, 219: s.35(3) round up to whole pound - OK. line 218: £12,570 s.35(1) - OK. line 219: reduced by half the excess over £100,000 ANI s.35(2) - OK. line 293 formula - OK. (The "reaches nil at £125,140" part cites S25, not mine.) |
| S13 s.57 | yes | .../section/57/data.xml | line 222, 308: s.57(2)-(3) CPI September, PA rounded up to £10 - OK. line 222/311/863: s.57(1) list does not include s.35(2) £100,000 limit - OK (it lists ss.35(1), 38(1), 43, 45(3)(a), 46(3)(a) and the ANI limits in ss.36(2), 45(4), 46(4); s.36 is omitted since FA 2014 and is not the £100,000 limit) |
| S14 s.58 | yes | .../section/58/data.xml (twice) | line 220, 435: Step 1 net income; Step 2 minus grossed-up Gift Aid; Step 3 minus gross amount of pension contributions with relief at source (gross = before tax deducted under FA 2004 s.192(1), s.58(3)); Step 4 add back trade union/police relief (ss.457, 458) - OK |
| S15 FA 2021 s.5 | yes | .../ukpga/2021/26/section/5/data.xml | line 218: PA £12,570 for 2022-23 to 2030-31, s.5(2) - OK. line 232: BRL £37,700 same years, s.5(1) - OK. s.5(3): s.21 and s.57 disapplied same years - OK. Years 2027-28 to 2030-31 added by FA 2026 s.10(2),(3),(4) (matches S22 s.10(2),(4) at line 232 and s.10(3)-(4) at line 218) - OK |

Counts: OK 33 claims, MISMATCH 1, UNCLEAR 0, NOT FETCHED 0.

##### MISMATCH details

1. uk.md line 202. Spec says S11 "itself does not show" the s.6(8) commencement. The S11 page does show it: textual-amendment note F4 reads (quoted briefly) "S. 25(3A) inserted (for the tax year 2027-28 and subsequent tax years) by Finance Act 2026 (c. 11), s. 6(6)(8)", and s.25(3A) is displayed in square brackets as prospective text. Substance of the rule and the S19 s.6(6),(8) citation are correct.
   Old text: `inserted by S19 s.6(6), and in force for 2027-28 onwards by S19 s.6(8), which S11 itself does not show]`
   New text: `inserted by S19 s.6(6), and in force for 2027-28 onwards by S19 s.6(8); S11 shows both in its note F4 and displays s.25(3A) as prospective text]`

##### UNCLEAR

None.

Observation (not a mismatch): S15's "Updated" column says "amended to 18/03/2026"; the page notes confirm the FA 2026 amendments are dated 18 March 2026. The S9 page's C20 link text reportedly reads "Finance Act 2025 s. 9(2)" while the note text says Finance Act 2026; the spec cites FA 2026 s.9, which is consistent with S4's note (FA 2026 s.9(1)). Cosmetic issue on the source page, no change needed.

##### Dagger verdicts

- §2.5 The personal allowance and its taper † (lines 217-225, citing S12, S13, S14, S15): OK. Amount £12,570, taper over £100,000 at one-half, round up to £1, freeze to 2030-31, s.57 £10 rounding, ANI steps and the non-indexation of the £100,000 limit all match the sources; no change needed. (The "nil at £125,140" and S24/S25/S33/S22 parts are outside S1-S15.)
- Other † items (§3.1, 3.3-3.7, §6, §11.2, 12.3, 12.4, 13.2, 13.3, 14.1, 14.3, 15.2, 15.3, 16.3) cite none of S1-S15 as a statutory authority: nothing to verify here.

### Sources S16 to S35

#### Citation check record: S16 to S35 (uk.md, checked 2026-12-02)

##### (1) Results

| Source | Fetched | URL(s) fetched | Claims checked and result |
|---|---|---|---|
| S16 FA 2026 enacted | yes | .../ukpga/2026/11/enacted | L43: date line "18th March 2026", no Royal Assent label seen - OK. L234: s.2 main rates 20/40/45 for 2026-27 - OK. L235: s.3(2) savings rates 20/40/45 for 2026-27 - OK. L849 (Q2): ss.1-3 charge and rates only for 2026-27 - OK |
| S17 s.4 | yes | .../section/4/enacted | L237, L322: s.4(1) amends ITA s.8, ordinary 8.75->10.75, upper 33.75->35.75; s.4(2) effect for 2026-27 and subsequent years - OK |
| S18 s.5 | yes | .../section/5/enacted | L235, L323, L848: savings 22/42/47 for 2027-28 - OK |
| S19 s.6 | yes (page + data.xml) | .../section/6/enacted and /data.xml; Sch 1 data.xml | L202, L325: s.25(3A) inserted by s.6(6), effective 2027-28 onwards by s.6(8) - OK. L210 new s.11CA - OK. L215, L737: s.17A property income via ITTOIA 2005 Part 3 Chs 3,7,8,9,10 - OK. L270: s.16A(3)-(4) ordering - OK. L236, L324: s.6(8) 2027-28 commencement - OK. L46 (§0 table): "inserts new ITA 2007 ss.6D, 11CA, 11CB, 16A and 17A" - MISMATCH (s.6 inserts 6D, 11CA, 16A, 17A; 11CB is only referred to in s.6, and is inserted by Schedule 1 "after section 11CA, as inserted by section 6(3)") |
| S20 s.7 | yes | .../section/7/enacted | L236, L324: property 22/42/47 for 2027-28 - OK |
| S21 s.8, Sch 2 | yes | .../section/8/enacted ; .../schedule/2/enacted | L242, L264: commencement by Treasury regulations, tax year must be after 2026-27 (s.8(2)-(4)) - OK. Sch 2 Part 1 para 1 / new Scotland Act s.80C(2BA) same limits - OK. Sch 2 Part 2 Senedd property rates - OK |
| S22 s.10 | yes | .../section/10/enacted | L218, L232, L308: BRL £37,700 (s.10(2)), PA £12,570 (s.10(3)), no uprating (s.10(4)) extended to 2028-29..2030-31 - OK |
| S23 contents, ss.70, 71 | yes | .../contents ; .../section/70/enacted ; .../section/71/enacted | L327, L468: ss.66-71 "Pension interests" (IHT); s.71 commencement deaths on/after 6 April 2027; s.70 income tax connected amendments - OK |
| S24 HMRC rates | yes | .../income-tax-rates-and-allowances-current-and-past | L218/233: PA £12,570, HRL £125,140 - OK. L244/L861: additional "Over £125,141" - OK. L237: dividends 10.75/35.75/39.35 - OK. L249/L253-258: Scottish bands 19% to £3,967 ... 48% over £125,140 as in force; updated 6 April 2026 - OK. L51 date 6 April 2026 - OK |
| S25 gov.uk rates | yes | https://www.gov.uk/income-tax-rates | L219: PA nil at £125,140 - OK. L244: "Over £125,140" - OK in substance (page prints lowercase "over"); immaterial |
| S26 Scottish Income Tax | yes | both URLs | L247, L417: Scottish rates on "wages, pension and most other taxable income"; "same tax as the rest of the UK" on dividends/savings - OK. L260: starter £12,571-£16,537 - OK |
| S27 Welsh Income Tax | yes | https://www.gov.uk/welsh-income-tax | L187: main home, longer than anywhere else - OK. L242: bands 0% to £12,570, 20/40/45, same boundaries as S25 - OK |
| S28 Scottish factsheet | yes | gov.scot factsheet | L247, L260, L262: UK PA/taper; total-income bands; Higher, Advanced, Top thresholds "assumed to be maintained" until 2028-29 - OK. Published 13 Jan 2026 - OK |
| S29 draft SRR page 2 | yes | gov.scot page 2 | L249-258: 19% to £3,967; 20% to £16,956; 21% to £31,092; 42% to £62,430; 45% to £125,140; 48% above - OK |
| S30 Scotland Act s.80D | yes | .../1998/46/section/80D | L186: UK resident plus condition A (close connection), B (no close connection elsewhere and more days in Scotland), C (MP/MSP) in s.80D(1)-(4); Welsh parliamentarian excluded s.80D(4A)-(4B) - OK |
| S31 STTG1000, STTG2000 | yes | both URLs | L247: charged on non-savings non-dividend income (STTG1000) - OK. L186: main place of residence in Scotland at least as much of tax year as elsewhere; "for that tax year" - OK. Updated 16 Dec 2021 - OK |
| S32 OOTLAR ch 1-2 | yes (first 100,000 chars read; measures cited all fell within them) | OOTLAR main page | L235 m1.1 savings 24/44/49 from 6 Apr 2027 - OK. L236, L264 m1.2 property 24/44/49, E/W/NI, Scotland and Wales set own - OK. L234, L849 m1.3 charge/rates for 2027-28 by legislation, no percentages - OK. L285 m1.4 PTA 2027-28 to 2029-30, 20% of gap, £1 per £3, Finance Bill 2026-27 - OK (Scottish/no-claim points are from S35, not m1.4; spec cites them jointly). L467 m1.17 excess LSDBA charged at marginal rate for year of payment, effective payments from 6 Apr 2024 - OK ("retrospective" is the spec's gloss). L466/L855 m1.18 two-year rule, payments on/after 28 Oct 2026 - OK. L600 m1.19 DB surplus from 6 Apr 2027 - OK. L638, L797 m1.32-1.33 Founders' relief and BADR limit from 6 Apr 2027 - OK. L748 m2.1 LEL £133/wk, other limits at 2026-27 levels until 2030-31 - OK. L625 m2.3 FTB ISA April 2029 replaces LISA for new savers, existing keep rules - OK. L624 m2.4 20% from 29 Oct 2026 above price cap - OK. L613 m2.5 cash ISA £20,000 kept - OK. Header "Updated 5 November 2026" - OK |
| S33 Annex A | yes | annex-a-rates-and-allowances | All figures OK for 2026-27 and 2027-28: PA £12,570; BRL £37,700; HRL £125,140; NSND 20/40/45; savings 20/40/45 then proposed 24/44/49; dividends 10.75/35.75/39.35; PSA £1,000/£500; DA £500; starting rate £5,000; Marriage Allowance £1,260; BPA; MCA; ISA £20,000; JISA £9,000; CGT 18/24; AEA £3,000; AA £60,000; MPAA £10,000; LSA £268,275; LSDBA £1,073,100; LEL £129->£133, PT £242, UEL £967; Class 4 £12,570-£50,270 6%/2%. L861: page says "Pensions Tax Allowance" and £13,037 - OK. L285: £13,319 - OK. (Class 1 8%/2% rates are not in the table; spec cites S124 too.) |
| S34 HMRC policy paper | yes | policy paper page | L235, L236, L848: proposed 24/44/49 savings and property; "current law" cites FA 2026 s.5 and s.7 without percentages and does not say proposal replaces them - OK. Published 29 Oct 2026 - OK |
| S35 Pension Tax Allowance explainer | yes | explainer page | L285: above SPA or reaches it in year; income at most full new SP £13,036.40; max £94; £1 per £3; gone at £13,319; Scottish at 20% basic rate; no refund; no claim; 2027-28 to 2029-30 - OK. L861: S35 "Pension Tax Allowance", £13,036.40 - OK (S35 also uses £13,037 as the start of the withdrawal range). Published 28 Oct 2026 - OK |

Counts: OK 60 or so individual claims; MISMATCH 1; UNCLEAR 0; NOT FETCHED 0.

##### (2) MISMATCH details

1. uk.md line 46 (§0 table, S19 row). The Act's s.6 does not insert ITA 2007 s.11CB. s.6 subsections (2)-(5) insert 6D, 11CA, 16A, 17A; s.6(3) text only refers to 11CB in new s.11CA(4)(b) and s.16A(1)(c). s.11CB is inserted by Schedule 1 ("After section 11CA, as inserted by section 6(3) of this Act, insert ... 11CB") (read from Sch 1 data.xml; s.6(7) says Sch 1 makes related amendments).
   - Old: `property income rates (inserts new ITA 2007 ss.6D, 11CA, 11CB, 16A and 17A, and new subsection s.25(3A))`
   - New: `property income rates (inserts new ITA 2007 ss.6D, 11CA, 16A and 17A, and new subsection s.25(3A); s.11CB, the Welsh property rates, is inserted by Schedule 1)`
   Not cited anywhere else in the file as a s.6 insertion (the body text cites 11CA, 16A, 17A correctly).

##### (3) UNCLEAR

None.

##### (4) Dagger verdicts (items citing S16-S35)

- §2.5 Personal allowance and taper: OK for S22, S24, S25, S33 (S22 s.10(3)-(4), £12,570, £100,000 limit, nil at £125,140 all match).
- §3.3 LSA and LSDBA (S33 figures £268,275 / £1,073,100 for both years): OK.
- §3.7 MPAA (S33 £10,000 both years): OK.
- §6 On death (S32 m1.17, m1.18; S23 ss.66-71): OK.
- §13.2 Cash ISA limit (S32 m2.5 £20,000 kept): OK.
- §13.3 Lifetime ISA (S32 m2.3 FTB ISA, m2.4 20% above cap from 29 Oct 2026): OK.
- §14.1 CGT rates and AEA (S33 18/24, £3,000; S32 m1.32-1.33): OK.
- §15.2 Annual allowance (S33 £60,000): OK.
- §16.3 Marriage Allowance (S33 £1,260): OK.
- §3.1, §3.4-3.6, §11.2, §12.3-12.4, §14.3, §15.3: no citation of S16-S35.

### Sources S36 to S50

#### Citation check S36-S50 (read 2026-12-02)

Note: WebFetch uses a small summariser; HMRC manual pages and some statute pages came back as paraphrase (quote-length limit), so manual claims were compared against close summaries, statute text against verbatim for S36, S44, S46.

| Source | Fetched | URL(s) | Claims and result |
|---|---|---|---|
| S36 | yes | https://www.legislation.gov.uk/ukpga/2004/12/section/279/data.xml | l.326, 336, 346, 759, 854: NMPA 55 from 6.4.2010 to before 6.4.2028, 57 from 6.4.2028, s.279(1)(a)(ii)-(iii) - OK. l.339: uniformed services stay at 55, s.279(1)(b) - OK ((b)(ii)). Table "substituted 24.2.2022" - OK (FA 2022 s.10(2)). l.585: "2028 rise applies to DB schemes too" cites only S37 - MISMATCH (citation, minor) |
| S37 | yes | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062100 | l.336 scheme may not pay before NMPA; 55 then 57 from 6.4.2028 - OK. l.339 ill-health, older protected ages before 2006 (page: right before 6 April 2006), scheme rules may set higher age - OK. l.585 DB access age - page says it does not address DB specifically (general registered-scheme rules) - see MISMATCH 1. l.854 Q7 "sources state only the age switch" - OK |
| S38 | yes | .../ptm062215 | l.339: protected pension age below 57 needs unqualified right, scheme rules allowing on 11 Feb 2021, held before 4 Nov 2021, scheme by scheme - OK (page also covers substantive transfer cases, omitted by spec; not a conflict) |
| S39 | yes | .../ptm171000 | l.356 LSA £268,275 - OK. l.357 per individual - OK. l.358 stand-alone lump sums use LSA - OK. l.360 excess taxed at marginal rate; PCLS needs some LSA left - OK. l.362 protections (primary, enhanced, fixed, individual) - OK. l.866 Q19 "PTM171000 cites ss.637P and 637Q" - OK |
| S40 | yes | .../ptm172000 | l.356 LSDBA £1,073,100 - OK. l.359 serious ill-health + LSDB use LSDBA; charity and trivial commutation LSDB excluded - OK. l.359 "payments from rights that crystallised under FA 2004 s.216" - MISMATCH 2 (S40 has no s.216 or pre-2024 exclusion). l.360 - OK. l.866 "cites s.637S" - OK (only s.637S cited) |
| S41 | yes | .../ptm173000 | l.358-359 relevant lump sums (PCLS, UFPLS, stand-alone; plus serious ill-health for LSDBA) - OK. l.359 exclusions: charity, trivial commutation - OK; s.216 - MISMATCH 2 (page says LSDB paid in respect of rights crystallised before 6 April 2024 are not relevant; no s.216). l.866 "cites s.636Q for LSA, s.637R for relevant BCE, s.637S for LSDBA" - OK |
| S42 | yes | .../ptm174100 | l.361 25% of lifetime allowance previously used deducted, nil floor, certificate alternative - OK. George example £100,000 -> £25,000 -> £243,275 - OK. l.358 Lilian: only 25% tax-free element (£2,500) debited - OK. l.384 - OK. l.364 conversion - OK |
| S43 | yes | .../ptm174200 | l.361 LSDBA reduced by 25%, 100% in two cases (serious ill-health lump sum pre-6.4.2024 under 75; death before 6.4.2024 under 75 with LSDB paid), nil floor - OK |
| S44 | yes | .../ukpga/2003/1/section/637P/data.xml | l.356 LSA £268,275, no indexation provision, single sentence - OK. l.866 "headed Individual's lump sum allowance" - OK |
| S45 | yes | .../ukpga/2003/1/section/637Q/data.xml and page | l.357 s.637Q(3)-(5) later events use what is left - OK. l.358 s.637Q(2),(5)-(6) previously used = sum of non-taxable amounts - OK. (2) names PCLS and UFPLS only; spec cites stand-alone to S39/S41, which is fine. l.866 title "Availability of individual's lump sum allowance" - OK. Only first 100,000 chars of the page read by summariser; subsections (1)-(8) all seen |
| S46 | yes | .../ukpga/2003/1/section/637R/data.xml | l.356 LSDBA £1,073,100, no indexation - OK. l.866 - OK |
| S47 | yes | .../ptm063220 | l.350 PCLS only on first designation from uncrystallised funds; no PCLS when existing drawdown fund buys annuity - OK. l.372 six months before to twelve months after entitlement - OK. l.398 none from funds already in drawdown - OK |
| S48 | yes | .../ptm063230 | l.369 permitted maximum = lowest of applicable amount, available LSA, available LSDBA; enhanced LSDBA ignored - OK. l.373 above maximum not a PCLS, unauthorised unless regulations (SI 2009/1171) authorise - OK. l.580 - OK. l.370 "disqualifying pension credit = pension-sharing credit from a pension already in payment" parenthetical not seen in S48/S49 text returned (definition unverified; spec's gloss, not contradicted) |
| S49 | yes | .../ptm063240 | l.370 drawdown applicable amount one-third of designated less disqualifying credit, para 2A - OK; example 1 (£400,000, £300,000, £100,000) - OK. l.371 lifetime annuity one-third of purchase price, existing drawdown amounts deducted, para 2B - OK. l.581 (A + 20C - D)/4, para 2C, example 4 (£40,000 + 20x£10,000)/4 = £60,000 - OK. l.582 20fg/(20+3f); example 7 f=15, g=£30,000 -> £138,461 - OK (page prints A as £138,641 in the working, a page typo; headline £138,461). l.583 example 8: see UNCLEAR 1 |
| S50 | yes | .../ptm063300 | l.380 UFPLS from uncrystallised money purchase at or after NMPA (or ill-health/protected age), any number - OK. l.381 25% tax-free, 75% taxed; permitted max = lower of available LSA and LSDBA; excess taxed at marginal rate - OK. l.382 not available with primary/enhanced protection plus lump sum protection over £375,000 at 5 April 2006 - OK (page also bars UFPLS where funds include a disqualifying pension credit; not stated by spec, no conflict). l.384 formula - OK. l.385 PAYE by payer - OK |

##### MISMATCH details
1. uk.md line 585 (§12.4 Access age; S36/S37): the statement that the 2028 rise applies to DB schemes is cited only to S37, which does not address DB schemes specifically; the statute S36 s.279(1)(a) does (any scheme that is not a uniformed services scheme).
   Old: `except on ill health or with a protected pension age (§3.1) [S37]. The 2028 rise applies to DB schemes too.`
   New: `except on ill health or with a protected pension age (§3.1) [S37]. The 2028 rise applies to DB schemes too [S36 s.279(1)(a)].`
2. uk.md line 359 (§3.3 What uses the LSDBA): "payments from rights that crystallised under FA 2004 s.216" is not in S40 (no s.216, no exclusion) or S41 (which says a lump sum death benefit paid in respect of rights crystallised before 6 April 2024 is not a relevant lump sum death benefit; no s.216). S62 is outside my range; the s.216 wording may be supportable there.
   Old: `and payments from rights that crystallised under FA 2004 s.216 [S40; S41; S62]`
   New: `and lump sum death benefits paid in respect of rights that crystallised before 6 April 2024 [S41]` (keep s.216 only if S62 states it, and cite S62 alone for it). Note S40 states the charity and trivial commutation exclusions; keep [S40; S41] on those.

##### UNCLEAR
1. uk.md line 583 (§12.4 Allowance cap, S49 example 8): the spec reports the page faithfully (applicable amount £101,250, available allowance £100,000, £3,750 not a PCLS), but the page's £3,750 is the excess over the applicable amount, while the permitted maximum is £100,000, so the excess over the permitted maximum would be £5,000. The example therefore does not cleanly illustrate "the lump sum above the allowance is not a PCLS". Proposed open question: "Q: S49 example 8 states £3,750 is not a PCLS (excess over the applicable amount £101,250), although the available allowance caps the PCLS at £100,000 (excess £5,000). Which figure does HMRC intend? The model caps the PCLS at the permitted maximum regardless."
2. (minor) uk.md line 370: the gloss of "disqualifying pension credit" as a credit from a pension already in payment was not confirmed in S48/S49 as returned by the summariser. Proposed wording: "Definition of disqualifying pension credit not read in S48/S49; not modelled."

##### Dagger verdicts
- §3.1 NMPA: OK; statute and manual agree on 55/57 and 6 April 2028; protected-age wording matches S38.
- §3.3 LSA and LSDBA: OK except the s.216 clause on line 359 (MISMATCH 2); amounts, per-person, transitional rule and examples verified.
- §3.4 PCLS: OK; permitted maximum, 2A/2B, one-third, timing and tax treatment verified.
- §3.5 UFPLS vs FAD: OK for the S50 and S45 claims (MPAA triggers cite S54-S56, not mine).
- §3.6 Annuity purchase: OK for the S47/S49 claims (one-third, no PCLS from existing drawdown); S53, S55, S56 not mine.
- §12.4 DB commutation: OK on formulas (para 2C, example 4, example 7); example 8 UNCLEAR 1; line 585 citation MISMATCH 1.

Counts: MISMATCH 2, UNCLEAR 2, NOT FETCHED 0.

### Sources S51 to S70

#### Citation check, S51 to S70 (uk.md, issue #65)

Method: each page fetched by curl (raw HTML, text-extracted) and, for summaries, by WebFetch. S59 read from /data.xml. HMRC manual pages all show "30 November 2026" in their Updated field (checked on all 12 manual pages fetched: PTM044210, 044220, 056510, 056520, 056530, 062400, 062701, 062730, 072430, 073010, 073200, 073600). Line numbers are uk.md lines.

Note on item numbers: PTM056520 (S55) and PTM056530 (S56) list their events without printed numbers (S55 has unnumbered headings, S56 has bullets). uk.md's "S55 item 1/4/6" and "S56 item 5" agree with the order of headings/bullets (S55: 1 new FAD, 4 UFPLS, 6 annuity that can decrease; S56: 5 annuity that cannot decrease). They are counted positions, not printed numbers.

##### (1) Table

| Source | Fetched | URL(s) fetched | Claims checked and result |
|---|---|---|---|
| S51 PTM062701 | yes | https://www.gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062701 | l349: uncrystallised until designated; part of pot can stay uncrystallised - OK. l387-388: designation optionally with PCLS; no minimum or maximum withdrawal - OK. l389: withdrawals are taxable pension income at marginal rate - OK (PAYE; page says member liable to income tax, marginal-rate wording is on S52). |
| S52 PTM062730 | yes | .../ptm062730 | l349 - OK. l389: taxable at marginal rate - OK. l390: MPAA triggered by first income withdrawal or short-term annuity payment, not by designation - OK. |
| S53 PTM062400 | yes | .../ptm062400 | l350: no new PCLS when an existing drawdown fund buys an annuity - OK. l371: PCLS max one-third of purchase price, excluding existing drawdown fund part - OK. l397: only from money purchase (uncrystallised, drawdown, FAD fund) - OK. l398 - OK. l399: taxed as pension income under PAYE - OK. l400: guarantee of any length since 6 April 2015 - OK. l401: since 2015 may decrease in any circumstances in contract - OK. |
| S54 PTM056510 | yes | .../ptm056510 | l406: MPAA £10,000 from 2023-24 - OK. l406, l693: unused MPAA not carried forward - OK. l409: applies from first-access year and every later year; only inputs after trigger count; two-way test, higher applies - OK. l410: per person - OK (page is about "the individual"). l690: "Default chargeable amount: total inputs − the annual allowance [S54]" - MISMATCH (minor, see below). l690: higher of two applies - OK. l692: S54 still states AAA £30,000 or less for 2023-24 onwards; examples use AA £40,000 - OK (confirms the stated conflict). l696: carry-forward from previous 3 tax years (2019-20 onwards) - OK. |
| S55 PTM056520 | yes | .../ptm056520 | l383: UFPLS trigger immediately before first UFPLS [item 4] - OK. l390: first payment from newly designated FAD fund [item 1] - OK. l401: annuity that can decrease triggers, immediately before first payment [item 6] - OK. l407: earliest event is when person "first flexibly accesses"; listed triggers (FAD first payment, UFPLS, annuity that can decrease, pre-2015 conversions, stand-alone lump sums with primary protection and over £375,000, scheme pension from scheme with fewer than 12 pensioners, overseas) - OK (the page also has flexible-drawdown declaration before 6 April 2015; covered by "others"). l410 - OK. |
| S56 PTM056530 | yes | .../ptm056530 | l374: PCLS does not trigger - OK. l401: annuity that cannot decrease except in prescribed circumstances does not trigger [item 5] - OK. l408: not triggers: PCLS, trivial commutation, small lump sum, scheme pension with at least 11 other pensioners, annuity that cannot decrease, capped drawdown within cap, beneficiary's FAD payments - OK. l462, l584: OK. l857 Q10: wording "cannot decrease except in prescribed circumstances" - OK. |
| S57 PTM044220 | yes | .../ptm044220 | l427: "No source read says which kinds of scheme use which method" - MISMATCH (S57 does say, see below). l427: RAS described for contributions paid net of relevant rate - OK. l430: scheme claims tax from HMRC and adds to fund; relevant rate = Scottish basic / Welsh basic / basic; £100 gross, £80 paid example (Margot) - OK. l431: Scottish starter-rate and non-taxpayers still get relief at Scottish basic rate; HMRC does not recover difference - OK. l432: higher of relevant UK earnings or basic amount £3,600; RAS only way for excess up to £3,600 when earnings below - OK. l433: higher-rate extra relief = rate difference on gross (£1,000 example: £200 paid by scheme, extra £200 via Self Assessment) - OK. l434: Scottish intermediate-rate taxpayer claims balance via Self Assessment - OK. l671: £3,600 relief at source link - OK (S57 and S58 both say basic amount £3,600 and RAS). |
| S58 PTM044210 | yes | .../ptm044210 | l427: net pay for contributions to employer's occupational scheme; member cannot choose method - OK. l432: RAS standard where earnings below £3,600 - OK. l442: employer deducts from gross pay before income tax; relief at marginal rate; no claim needed - OK. l443: relief at marginal rate - OK. |
| S59 FA 2004 s.192 | yes | https://www.legislation.gov.uk/ukpga/2004/12/section/192/data.xml | l430: s.192(1)-(3) deduct and retain at relevant rate; (2) deemed tax paid; (3) scheme recovers from HMRC - OK. s.192(1A): relevant rate Scottish basic / Welsh basic / basic, in each case if HMRC notify the scheme administrator - OK. l433: s.192(4) on claim, basic rate limit and higher rate limit increased by the amount of the contribution when higher or additional rate income would otherwise be charged - OK. s.192(4A) Scottish taxpayer with income at a Scottish rate above Scottish basic: Scottish basic rate limit and any other Scottish limit above it increased - OK. s.192(4B) Welsh taxpayer with income at Welsh higher/additional: basic rate limit and higher rate limit increased - OK. Quoted words "are increased by the amount of the contribution" - OK in all three. l433: "(2) treats the member as having paid the tax deducted" - OK. l434 - OK. l852 Q5: (4) not limited to non-Scottish taxpayers - OK (text of (4) has no such limit). |
| S60 Low Earner's Pension Payment | yes | https://www.gov.uk/government/publications/low-earners-pension-payment-tax-relief-for-net-pay-arrangements | l443: pays people in net pay schemes who did not benefit from relief, from 2024-25; page gives no amount - OK. l864 Q17 - OK. Published 23 November 2026 - OK. |
| S61 gov.uk inherit pension | yes | https://www.gov.uk/tax-on-pension-death-benefits | l453, l761: 75 age split - OK. l458-459: lump sums under 75 tax-free up to the LSDBA; 75 or over taxed by provider - OK. l460: annuity/new drawdown fund under 75 no tax; 75 or over income tax deducted by provider - OK. l461, l595: DB scheme pension taxed at any age - OK. l466, l855: page still describes the two-year rule - OK. |
| S62 PTM073010 | yes | .../ptm073010 | l355/l359 (l359 is §3.3 "What uses the LSDBA"): exclusions charity LSDB, trivial commutation LSDB, s.216 rights - OK. l458-459: tested against LSDBA, excess taxed at recipient's marginal rate - OK. l464: deceased's LSDBA, not recipient's - OK. l465: special lump sum death benefits charge 45% on non-qualifying persons (company, trustee, PR etc.) - OK. |
| S63 PTM073200 | yes | .../ptm073200 | l453, l458: uncrystallised funds LSDB: under 75 tax-free within LSDBA, 75+ taxable - OK. l466: two-year rule before 28 October 2026; none on or after - OK. |
| S64 PTM073600 | yes | .../ptm073600 | l459: FADF lump sum death benefit tested against LSDBA except rights crystallised under s.216 FA 2004; 75+ taxable - OK. l466 - OK. (The bracketed reading "before 6 April 2024" is the spec's own inference, flagged by the spec; the page does not say it.) |
| S65 PTM072430 | yes | .../ptm072430 | l460: beneficiary's drawdown tax-free if member/beneficiary under 75, taxable at marginal rate if 75+, PAYE - OK. l466: for designations before 28 October 2026 two-year rule applies; none for payments on or after - OK. |
| S66 ISA "If you die" and Overview | yes | https://www.gov.uk/individual-savings-accounts/if-you-die ; https://www.gov.uk/individual-savings-accounts | l471: ends when executor closes it, estate administered, or provider closes 3 years and 1 day after death; no income tax or CGT until then - OK. l478: ISA forms part of estate for IHT - OK. l474, l607: £20,000 in 2026 to 2027 - OK. l608: 18 or over to open - OK. l609: "save tax-free" (overview) - OK as cited; the page does not itself list interest, dividends, gains or withdrawals separately. |
| S67 APS guidance | yes | https://www.gov.uk/guidance/manage-additional-permitted-subscriptions-into-an-isa | l472: living together at death, not separated under court order / deed / broken down - OK. l473: higher of value at death or when it ceased to be a continuing account; no mixing of dates - OK. l474: on top of annual limit - OK. l475: series of subscriptions up to limit; cash, S&S, IF ISA, LISA within own limits - OK. l476: cash within 3 years of death or 180 days after administration complete if later; in specie within 180 days of beneficial ownership - OK. l477: separate limit per manager; unused balance cannot be used with another - OK. l630 - OK. Last updated 6 April 2024 - OK. |
| S68 Tax on dividends | yes | https://www.gov.uk/tax-on-dividends ; https://www.gov.uk/tax-on-dividends/how-dividends-are-taxed (served the same text) | l276: add all dividend income to other income to find the band - OK. l276: worked example puts the £500 allowance dividends inside the basic-rate band (taxable income £20,000 in the basic band, no tax on £500 because of allowance) - OK. l853 Q6 - OK (spec itself says it is inference). |
| S69 Tax on savings interest | yes | https://www.gov.uk/apply-tax-free-interest-on-savings/how-much-is-tax-free | l273: starting rate £5,000, available if other taxable income below £17,570 (spec: "£17,570 or more ... none is left") - OK. Reduced £1 for each £1 of other income above PA - OK. l276: add all interest to other income to find band - OK. |
| S70 2022 policy paper | yes | https://www.gov.uk/government/publications/low-earners-anomaly-pensions-relief-relating-to-net-pay-arrangements/pensions-relief-relating-to-net-pay-arrangements | l443: net pay gives relief at marginal rate such as 0%; RAS gives 20% top-up even to non-taxpayers - OK. Top-up equals income tax relief not already received at relevant rate (basic) - OK. Published 20 July 2022 - OK. l864 - OK. |

##### (2) MISMATCH details

M1. uk.md line 690, S54: S54 tests the total pension input amount against the **available** annual allowance (annual allowance, tapered if applicable, plus carry-forward from the previous 3 or 4 tax years), not the bare annual allowance.
- Old: `- **Default chargeable amount**: total inputs − the annual allowance [S54].`
- New: `- **Default chargeable amount**: total inputs − the available annual allowance (the annual allowance for the year, tapered if it applies, plus any unused allowance carried forward) [S54].`
(Not a figure error; bears on §15.4 where carry-forward is not modelled, so say so there. Note S54's own worked examples use the bare AA only because carry-forward is nil.)

M2. uk.md line 427, S57: the spec says no source says which schemes use which method. S57 does give some: a registered pension scheme must operate relief at source unless the rules let it operate net pay or accept gross contributions; any member can use RAS except where (a) the member is an employee and the scheme has chosen net pay for all employee members, (b) a public service scheme or marine pilots fund that does not operate net pay and does not choose RAS, (c) a retirement annuity provider does not operate RAS (relief by claim instead). The conclusion (method is a per-account fact the user enters) still holds.
- Old: `No source read says which kinds of scheme use which method, so the spec makes no claim about it:`
- New: `S57 says a registered scheme must operate relief at source unless the rules allow net pay or gross contributions, that an employer's scheme may choose net pay for all its employee members, and that a retirement annuity provider may decline relief at source; it does not say which schemes in practice use which, so the spec makes no claim about that:`

##### (3) UNCLEAR

None that block. One note for the Verifier, not a defect: l609 cites S66's overview ("save tax-free") for the whole of "interest, dividends and gains ... free of income tax and CGT, and withdrawals are not income". The page supports the first part only in general terms (and "no Income Tax or CGT" for the continuing account after death). Proposed open-question wording if the lead wants it recorded: "Q-new. ISA tax treatment. gov.uk S66 says only that ISA savings are tax-free; the statutory basis (ITTOIA/TCGA ISA exemptions, ISA Regulations 1998) was not read. Confirm." Suggest also that l609 wording be softened to "gov.uk says saving in an ISA is tax-free [S66]".

##### (4) Dagger verdicts (items citing S51 to S70)

- §3.5 UFPLS vs flexi-access drawdown (l378-390): OK. S51, S52 and S55/S56 support designation, no minimum or maximum, marginal rate, MPAA trigger timing.
- §3.6 Annuity purchase from a DC pot (l396-401): OK. S53, S55, S56 support what can buy, no PCLS from existing drawdown, any guarantee length, decrease rule, MPAA triggers. (S49 and S47 parts are other checkers'.)
- §3.7 MPAA and triggers (l405-410): OK. S54, S55, S56 confirm £10,000, triggers, non-triggers, no carry-forward, every later year.
- §3.3 LSA/LSDBA (l355) and §3.4 PCLS (l368), only the S53, S56, S62 cites: OK (S62 exclusions; S56 PCLS does not trigger MPAA; S53 annuity PCLS).
- §6 On death (l450-478): OK. S61, S62, S63, S64, S65, S66, S67 all confirm; two-year rule change from 28 October 2026 confirmed in S63, S64, S65, and S61 still describes the old rule.
- §15.3 MPAA test in full (l687-693): OK for the S54 source conflict (S54 still says AAA £30,000 or less; examples use £40,000 AA). One minor wording MISMATCH (M1) on the default chargeable amount.
- §15.2 annual allowance (l678-): no S51-S70 claim except none; not applicable.
- §5 (not marked †) has M2.

### Sources S71 to S84

#### Citation check S71-S84 (read 2026-12-02)

| Source | Fetched | URL(s) | Claims checked and result |
|---|---|---|---|
| S71 | yes | gov.uk/new-state-pension/what-youll-get | uk.md 492: full rate £241.30 a week - OK (page gives no tax year; year comes from S81/S72, see note). 499/536/545: protected payment rises in line with CPI - OK. 497: 35 yrs for full rate where record starts after April 2016 - OK. |
| S72 | yes | gov.uk/.../proposed-benefit-and-pension-rates-2027-to-2028 (published 11 Nov 2026) | 492: £241.30 (26/27), £250.70 (27/28), "proposed" - OK. 499/545/525: protected payment 3.80% / 3.50% - OK. 545: basic pension (Cat A or B) £184.90 / £192.10 - OK. 545: additional pension 3.80% / 3.50% - OK. 525: increments 3.80% / 3.50% (own and inherited) - OK. |
| S73 | yes | gov.uk/.../budget-2026-a-gad-technical-bulletin (published 30 Oct 2026) | 492: SoS formally confirmed 2027-28 increase on 28 Oct 2026, 3.9% to £13,036.40 - OK (250.70 x 52 = 13,036.40). 535: Adjusted Triple Lock from April 2030, highest of 2.5%, inflation, or earnings-ratio leg measured against April 2029 - OK. 535: S73 does not say it is/will be legislated - OK (no legislation wording near it). |
| S74 | yes | legislation.gov.uk/ukpga/1995/26/schedule/4 | 505-513: para 1(6) 66th birthday for births after 5 Oct 1954 and before 6 Apr 1960 - OK; (7) Table 3 all 11 bands 66y1m..66y11m - OK; (8) 67 for births after 5 Mar 1961 before 6 Apr 1977 - OK; (9) Table 4 all 12 dates - OK (compared row by row); (10) 68 for births after 5 Apr 1978 - OK. 515: para 1(7A) three dates (31 Jul 1960 -> 30 Nov 2026; 31 Dec 1960 -> 30 Sep 2027; 31 Jan 1961 -> 30 Nov 2027) - OK. Table 4 rows beyond what the spec lists are none. Header "no outstanding effects on para 1" - OK (outstanding list has no entry on para 1). 519: Schedule labelled E+W+S - OK. |
| S75 | yes | legislation.gov.uk/ukpga/2014/19/section/26 | 505/510/515: s.26 amends para 1(6) and (8), substitutes (7) and Table 3 with new (7A) - OK. NOTE: s.26 does not itself insert Table 4 or (9)/(10); spec cites "[S74 para 1(9), Table 4]" for those (not S75), so OK. |
| S76 | yes | legislation.gov.uk/ukpga/2014/19/section/3 and /data.xml (fetched by curl too) | 496: s.3(2) reduced rate = 1/35 x person's number of qualifying years, of the full rate - OK. Compared: MathML in XML is mfrac 1/35, times, "the person's number of qualifying years." Statement "1/35 x N x full rate" matches. 494: s.3 in force 6 Apr 2016 - OK. |
| S77 | yes | legislation.gov.uk/ukpga/2014/19/section/4 | 499: S77 is the transitional rate in law - OK. 495: s.4(2) minimum qualifying years set by regulations, max 10 - consistent with reg 13(2) - OK. |
| S78 | yes | legislation.gov.uk/ukpga/2014/19/section/17 (text + data.xml) | 525: increment per whole week s.17(3), specified percentage s.17(4)-(5) - OK; no increase if under 1% of weekly rate s.17(2) - OK; increase uprated under up-rating order s.17(6) - OK. 869 Q22 same - OK. |
| S79 | yes | legislation.gov.uk/uksi/2015/173/regulation/10 (+data.xml) ; /regulation/13 | 525/869: reg 10 specified percentage one-ninth of 1% (for s.17(4)) - OK. 495: reg 13 minimum 10 qualifying years for s.2(3) (reg 13(1)) and s.4(2) (reg 13(2)) - OK. Note: reg 13 is noted as excluded from 6 Apr 2016 by the Transfer of State Pensions and Benefits Regs 2007 (as amended) - irrelevant. |
| S80 | yes | gov.uk/deferring-state-pension/if-you-reach-state-pension-age-on-or-after-6-april-2016 | 525/526/869: 1% per 9 weeks, min 9 weeks, "just under 5.8%" per 52 weeks, £13.99 on £241.30, 104 weeks £27.99 / 11.6% - OK. 526 the statute arithmetic 52/900 x 241.30 = 13.94 and 104/900 x 241.30 = 27.88 recomputed - OK. 493: arrears example £12,547.60 = 52 x 241.30 - OK. 527: up to 52 weeks arrears as one-off, no interest - OK. 525/531/536: extra usually rises with CPI - OK. |
| S81 | yes | gov.uk/government/publications/your-new-state-pension-explained/your-state-pension-explained | 491: SPA on/after 6 Apr 2016 - OK. 492/497: £241.30 (2026-27), 35 yrs full - OK. 499: starting amount = higher of old and new rules with contracting-out deduction - OK. 499: each further year adds ~£6.89 until full rate or SPA, and £230.25/35 discrepancy (really £6.58; £241.30/35 = £6.89) - OK. 499: protected payment "uprated each year by CPI [S71; S81; S72...]" - MISMATCH (minor): S81 does not say protected payments rise with CPI (that is S71). 529: no deferral credit while on certain benefits - OK. Header: updated 6 Apr 2026 and "correct as of April 2019" disclaimer - OK. |
| S82 | yes | gov.uk/new-state-pension/inheriting-or-increasing-state-pension-from-a-spouse-or-civil-partner | 548: new State Pension not inherited, based on own NI record - OK. 549: additional pension part, half protected payment, deferral extra/lump sum, remarriage before SPA ends it, married women's reduced rate election - OK. 549: "each under conditions about when the marriage began (before 6 April 2016)" - MISMATCH (minor): the deferral item has no marriage-before-2016 condition. |
| S83 | yes | legislation.gov.uk/ukpga/1992/5/section/150A | 534: annual review of full-rate new State Pension (s.3(1) PA 2014) and basic pension against general level of earnings; if earnings rose, draft order must raise by at least that percentage - OK. Neither prices nor 2.5% appears - OK. (s.150A(1)(za), (2)). |
| S84 | yes | gov.uk/government/collections/third-state-pension-age-review | 518: collection lists terms of reference (21 Jul 2025) and call for evidence (added 18 Aug 2025, closed) and no outcome; last updated 18 Aug 2025 - OK. The 24 Oct 2025 close date is not on the S84 page, but spec attributes it to S126 (not my source) - not checked. |

Note on S71 year: uk.md 492 cites S71 for "£241.30 a week in 2026/27"; S71 states the rate but no tax year. S81 and S72 give the year, so the claim stands as cited with three sources. No change needed.

##### MISMATCH details

1. uk.md line 499 (minor citation):
   old: `paid on top and uprated each year by CPI [S71; S81; S72 shows the protected payment uprated 3.80% for 2026-27 and 3.50% for 2027-28]`
   new: `paid on top and uprated each year by CPI [S71; S72 shows the protected payment uprated 3.80% for 2026-27 and 3.50% for 2027-28]`
   Reason: S81 defines the protected payment but says nothing about its uprating; S71 states CPI. (S81 stays cited for the definition elsewhere in the same bullet.)

2. uk.md line 549 (minor over-generalisation):
   old: `each under conditions about when the marriage began (before 6 April 2016) and when the deceased reached State Pension age or died`
   new: `each under conditions about when the marriage began (before 6 April 2016, for the additional pension and the protected payment) and when the deceased reached State Pension age or died (for the deferral extra, the couple must have been married at death and the deceased reached State Pension age before 6 April 2016)`
   Reason: per S82 the deferral item has no marriage-start-date condition.

##### UNCLEAR

None. (Optional: 518 close date 24 October 2025 is not on S84; it rests on S126, outside my range. Proposed wording if S126 does not confirm: "the call opened 18 August 2025 [S84]; the closing date was not confirmed.")

##### Dagger verdicts

- §11.2 State Pension age † (lines 504-520), cites S74, S75, S84: OK. Every band, Table 3 and 4 date, and the three 7A dates match the printed schedule; S75 amendments and "no outstanding effects on para 1" confirmed; the review has no outcome on S84.
- §11.3 "Source discrepancy †" (line 526), cites S80: OK. S80 figures (£13.99, £27.99, 5.8%/11.6%) are as stated; statute arithmetic (1/9 of 1% per week, reg 10 + s.17) gives £13.94 and £27.88 as the spec says.

### Sources S85 to S98

#### Citation check S85-S98 (2026-12-02)

All pages fetched with WebFetch (small summariser; verbatim passages asked for, paraphrase returned where quoting is capped). No XML formulas are cited by these sources.

| Source | Fetched | URL(s) | Claims checked and result |
|---|---|---|---|
| S85 | yes | legislation.gov.uk/ukpga/2003/1/section/577 | line 500: State Pension is pension income under s.577, which includes pensions under PA 2014 Part 1 - OK (s.577(2) state pension covers "any provision of Part 1 of the Pensions Act 2014"). Note: the claim "within ITEPA 2003 Part 9" is not itself shown on the section page text read (s.577 sits in Part 9); not contradicted. |
| S86 | yes | gov.uk/tax-on-pension | line 500: State Pension taxable - OK ("You'll usually pay tax on income from your pensions. This includes your State Pension.") |
| S87 | yes | gov.uk/tax-national-insurance-after-state-pension-age | line 749: most people stop paying NI after SPA; Class 4 stops from the 6 April after - OK |
| S88 | yes | gov.uk/hmrc-internal-manuals/pensions-tax-manual/ptm062340 | line 590: reductions on/after 6 Apr 2016 for members reaching SPA on/after that date - OK; window 60th birthday to later of 65th and SPA - OK; limit 200% of full rate per PA 2014 s.3(1) - OK; example full rate £8,500, limit £17,000, reduction £10,000 allowed - OK; otherwise scheme pension payable for life at no less than initial rate - OK; 2 x £241.30 = £482.60 arithmetic - OK. line 592 validation (200%, 52 weeks) is the spec's own modelling, not a sourced claim. |
| S89 | yes | legislation.gov.uk/ukpga/1995/26/section/51 | line 573 (dagger): s.51(2) duty to increase by at least "appropriate percentage", for service on/after 6 Apr 1997 (s.51(1)) - OK; registered, non-public-service scheme - OK; s.51(3)-(4) exemption where rules give at least lower of CPI and default percentage - OK; defaults 5% category X, 2.5% category Y, (4A)-(4C), (4ZF) - OK; category definitions and "treated as two" - OK; RPI route (4ZA)-(4ZD) - OK; "commencement day" not defined in text read, amendment notes 15.3.2005 / 6.4.2005 - OK (consistent with spec's open question). line 574: exclusions s.51(1)(a)(iii) money purchase, (6) pension credits and voluntary contributions, (7)-(8) cash balance - OK. line 871 Q24(a),(b) - OK. (s.54 not read by me either.) |
| S90 | yes | legislation.gov.uk/ukpga/1993/48/schedule/3/paragraph/2 | line 566: SoS order each year gives higher and lower percentages - OK (2(1)); lesser of price rise and cap - OK (2(3),(3A)); 5% and 2.5% a year compound - OK (2(6)); member's percentage from order made in calendar year before the year they reach NPA, complete years of deferment - OK (2(7); the "pre-pension period" is defined in para 1, not read). line 568/871(c): lower cap introduced 2009 (in force 6 April 2009, PA 2008) - OK. |
| S91 | yes | legislation.gov.uk/uksi/2026/1243/made | line 567: 2026 period (1 Jan - 31 Dec 2026): higher 3.5%, lower 2.5% - OK (last table row 1 Jan 2026 - 31 Dec 2026: 3.5% / 2.5%); no lower percentage for periods starting before 1 Jan 2009 - OK (Explanatory Note). Observation (not a mismatch): the order is made 24 Nov 2026, in force 1 Jan 2027, and the note says it applies to persons reaching NPA in 2027. |
| S92 | yes | gov.uk/lifetime-isa ; gov.uk/lifetime-isa/who-can-open-a-lifetime-isa | line 607: LISA subscriptions count towards annual ISA limit - OK; line 619: 18 or over and under 40, UK resident, or Crown servant/armed forces/spouse - OK (civil partner also mentioned); line 620: £4,000 a year until 50 - OK; first payment before 40 - OK; after 50 account stays open and keeps earning - OK; line 621: 25% bonus, max £1,000 a year - OK. |
| S93 | yes | gov.uk/guidance/lifetime-isa-withdrawal-charges-and-charge-free-withdrawals | line 622: charge-free on 60th birthday, terminal illness, death, first home at or under £450,000 - OK; line 623: 25% charge; example £4,000 net / £5,333.33 gross / £1,333.33 charge, charge is 25% of gross - OK; line 624: 20% for first-home purchases over £450,000 for withdrawals on/after 29 Oct 2026 - OK; line 627: death is charge-free - OK. Note: HMRC's example is framed as a failed house purchase charged retrospectively; the arithmetic is as the spec states. 12-month rule is not on this page (spec cites it to S94 para 6(11), OK). |
| S94 | yes | legislation.gov.uk/uksi/1998/1870/schedule | line 621: para 1(1) bonus 25%, claim period 6th to 5th - OK; paid within 14 days after due date is para 2(5)(a) (spec cites "para 1-2", acceptable); line 622: para 4(1) age 60, 4(2) terminal illness expected to live less than one year, 4(3) transfer to another LISA, 6(3) £450,000 cap, 6(11) at least 12 months after first payment - OK; line 623: para 5(b) 25% - OK; line 762: para 4(1) 60th birthday - OK. Page already shows the 29 Oct 2026 substitution of para 5. |
| S95 | yes | legislation.gov.uk/uksi/2026/1130/made | line 624: reg 5, new paras 5(a) and 6A, 20% - OK; reg 1(3) effect for withdrawals on/after 29 Oct 2026 - OK; made 27 Oct, in force 29 Oct - OK. The £450,000 figure is not on this SI (it is in S94 para 6(3)); spec cites it to S93/S94 elsewhere, OK. line 791 - OK. |
| S96 | yes | legislation.gov.uk/uksi/2026/1018/made ; /uksi/2026/1018 | line 613: made 10 Sept 2026, in force 6 Apr 2027, £12,000 cash limit for age 64 or under at end of tax year, stops stocks-and-shares to cash transfers (65 or over exempt) - OK; line 614 and Q25: latest-version page lists revocation by SI 2026/1218 reg 12 as an effect yet to be applied - OK. Explanatory Memorandum PDF not fetched (not needed for the claims). |
| S97 | yes | legislation.gov.uk/uksi/2026/1218/made | line 613, 872: made 18 Nov 2026, in force 6 Apr 2027, reg 12 revokes SI 2026/1018 - OK. |
| S98 | yes | gov.uk/.../tax-free-savings-newsletter-24-october-2026 | line 613, 872, 792: published 29 Oct 2026; £20,000 cash limit retained from 6 Apr 2027; the £12,000 cut and its anti-circumvention rules will not take effect; 2026 regulations to be revoked - OK. |

##### MISMATCH details
None.

##### UNCLEAR
None requiring a decision. Minor notes for the lead:
- S85 line 500: "within ITEPA 2003 Part 9" - the section page text read does not show the Part heading; the section is s.577 and applies to the State Pension. Not contradicted. No change proposed.
- S89 / S90: "appropriate percentage" (s.54) and "pre-pension period" (Sch 3 para 1) not read by me either; the spec already lists these as open (Q24).
- S96/S97: the legal reading that a same-day revocation prevents SI 2026/1018 operating is the spec's own inference (already Q25); the sources confirm both facts and HMRC's statement.

##### Dagger verdicts
- 12.3 Indexation in payment (LPI) (line 572, cites S89): OK. Every figure and subsection reference checked; open points are already flagged.
- 13.2 Cash ISA limit from April 2027 (line 612, cites S96, S97, S98): OK. Dates, amounts, ages and revocation all confirmed; Q25 inference is correctly flagged.
- 13.3 Lifetime ISA (line 618, cites S92, S93, S94, S95): OK. All rates, ages, limits, paragraph numbers confirmed.
- 12.4 (line 579) cites S48/S49/S56/S37/S61, none in my range: not checked.

### Sources S99 to S112

#### Citation check S99-S112 (read 2026-12-02)

| Source | Fetched | URL(s) fetched | Claims checked and result |
|---|---|---|---|
| S99 TCGA s.1H | yes | legislation.gov.uk/ukpga/1992/12/section/1H (+/data.xml) | line 638: 18% and 24% rates [s.1H(3)] - OK (s.1H(3) gives 18% or 24%; (4) refers rate question to s.1I). line 638: BADR (s.169N) and investors' relief (s.169VC) at 18% [S99] - OK (s.1H(1) is subject to 169N/169VC at 18%). |
| S100 TCGA s.1I | yes | .../section/1I/data.xml | line 640: any income at a higher income tax rate -> all gains 24% [s.1I(1)] - OK. line 641: gains up to unused basic rate band 18%, rest 24% [s.1I(2),(7)-(9)] - OK ((2) higher rate excess at 24%; (7)-(9) allocation at 18%, unallocated at 24%). |
| S101 TCGA s.1J | yes | .../section/1J/data.xml | line 640: higher income tax rate = higher/default higher, savings higher, dividend upper, property higher from 2027-28; additional not listed [s.1J(1)] - OK. line 641: unused part = basic rate limit minus Step 3 income [s.1J(1),(7)] - OK. line 642: Scottish/Welsh taxpayers assumed not to be [s.1J(6)] - OK. |
| S102 TCGA s.1K | yes | .../section/1K/data.xml | line 637: £3,000 [s.1K(2)] - OK; (3) omitted - OK (omitted from 2025-26 by FA 2025); deducted after same-year losses, before earlier-year losses [(4)] - OK (also before later-year losses where s.62 applies; not contradicted); most beneficial regardless of rate [(5)] - OK; never makes a loss [(1)] - OK. line 646: [s.1K(5)] - OK. line 795/873-related "no indexation provision" - OK. |
| S103 gov.uk CGT rates | yes | gov.uk/capital-gains-tax/rates | line 637, 638, 642: £3,000, 18%/24%, £37,700 basic rate band 2026-27 - OK. line 645 examples: taxable income £20,000, gains £12,600 -> £9,600, £1,728; gains £52,600 -> £49,600, £17,700 at 18%, £31,900 at 24%, £10,842 - OK. |
| S104 CG21204 | yes | gov.uk/hmrc-internal-manuals/capital-gains-manual/cg21204 | line 642: confirms s.1J(6) assumption - OK. line 643: band extended by relief-at-source contributions (FA 2004 s.192(4)) and Gift Aid - OK. §0: page says not yet updated for rates from 30 Oct 2024, updated 30 Nov 2026 - OK. Note: spec's Scottish-taxpayer s.192(4) reading (line 643) is the spec's own inference; the page says only "not Scottish or Welsh taxpayer" - flagged as inference, already in §9 Q5. |
| S105 CG10246 | yes | gov.uk/hmrc-internal-manuals/capital-gains-manual/cg10246 | line 638: residential 18%/24% and other gains 10%/20% for 6 Apr 2024 to 29 Oct 2024 - OK (page gives the period 6 April 2024 to 29 October 2024). |
| S106 TCGA s.104 | yes | .../section/104/data.xml | line 649: same class, same person/capacity pooled as one asset [s.104(1),(3)] - OK; part disposal [s.104(6)] - OK. line 873 Q26 - OK. |
| S107 TCGA ss.62, 58 | yes | .../section/62/data.xml ; .../section/58/data.xml | line 652: on death no disposal, acquirer takes at market value at death [s.62(1)] - OK. Spouses/civil partners living together no gain/no loss [s.58(1A)-(1B)] - OK ((1A) no gain no loss; (1B) spouses/civil partners living together). |
| S108 gov.uk sell home | yes | gov.uk/tax-sell-home | line 655: one home, lived in as main home all the time owned, not let part, no exclusive business use, grounds under 5,000 m2, not bought just to make a gain - OK. |
| S109 TCGA s.223 | yes | .../section/223/data.xml | line 655: exempt fraction = residence time over whole ownership, always counting last 9 months [s.223(1)-(2)] - OK; some absences count [s.223(3)] - OK. |
| S110 gov.uk sell property | yes | gov.uk/tax-sell-property ; .../work-out-your-gain | line 657: gain = price less selling, buying, improvement costs (not maintenance), joint owners own share, market value for gift/inherited-unknown IHT value/pre-April 1982 - OK. line 659: report and pay within 60 days on most UK property sales - OK. |
| S111 FA 2004 s.228 | yes | .../section/228/data.xml | line 679: £60,000 for 2023-24 and later [s.228(1)], Treasury order [s.228(2)] - OK; no indexation provision - OK. line 795 - OK. |
| S112 FA 2004 s.228ZA | yes | .../section/228ZA and /data.xml | line 681: £1 per £2 above £260,000, rounded down to whole pound, floor £10,000 [(1)-(2)] - OK (the rounding applies to the reduction; floor is in (1)); high-income = AI > £260,000 and threshold income > £260,000 minus s.228 amount [(3)] - OK (£200,000 is the spec's arithmetic at £60,000, correct); reduction (AI - £260,000) x 1/2 in text and image - OK (page formula is an image with no alt text; XML holds MathML (AI - 260000) x 1/2 and the image resource ukpga_20040012_en_epp_090.gif; I compared the XML only, did not view the gif). line 682: threshold income (5): net income + salary-sacrifice/flexible remuneration reduction - relief-at-source contributions (before s.192(1) deduction) - lump sum death benefit; 9 July 2015 in (6) - OK. line 683: adjusted income (4): net income + s.193(4)/194(1) reliefs + employment-income deductions + total pension input amount (s.229(1)) - contributions - lump sum death benefit - OK for all but the employer wording: see UNCLEAR. line 685: no indexation of £260,000/£200,000/£10,000 - OK (none in the section). line 795 - OK. |

##### MISMATCH details
None.

##### UNCLEAR
1. uk.md line 683: "the member's own contributions to registered schemes, which excludes contributions by the member's employer or a former employer ... [S113, Step 4]". The statute S112 s.228ZA(4)(d)(ii) deducts contributions "paid by or on behalf of the individual" under registered schemes of which they are a member; it does not itself say employer contributions are excluded (that is cited to S113, not in my range). Not a mismatch against S112 as cited (the claim cites S113), but the plain statutory words are wider ("on behalf of"). Proposed open-question wording: "Q?: s.228ZA(4)(d)(ii) deducts contributions paid by or on behalf of the individual; the spec follows PTM057100 Step 4 in excluding employer contributions from the deduction. Confirm the exclusion against the statute's s.229 definitions or PTM057100."
2. uk.md line 643: Scottish taxpayer's basic rate band extension by s.192(4) is the spec's own reading; S104 and s.1J(6) say only that the person is assumed not to be Scottish/Welsh. Already flagged to §9 Q5; no change needed.

##### Dagger verdicts
- 14.1 Rates and the annual exempt amount (cites S99-S103, S105): OK - rates, £3,000, s.1I/1J rules, £37,700 and both worked examples agree with sources.
- 14.3 Property sales (cites S108-S110): OK - conditions, 9-month rule, gain computation and 60-day reporting agree with sources.
- 15.2 The annual allowance (cites S111, S112): OK on S111/S112 figures and structure; one UNCLEAR on the employer-contribution wording in the adjusted income deduction (item 1 above, cited to S113).
- 15.3 (cites S114, S54, S113 only): no S99-S112 citation; not checked here.

### Sources S113 to S126

#### Citation check S113-S126 (uk.md, read 2026-12-02)

Method: WebFetch (small summariser) on each URL; for S114 s.227B and S120 s.55C and S122 s.274AA I also curled `/data.xml` and read the XML text directly. The printed-page formula image for s.227B could not be viewed (page text omits it); I compared the XML (formula element reads AA minus 10,000, where-clause defines X, commentary F3/F6 records FA 2021 Sch 5 para 13(2) substituting X) with the summariser's reading of the page. Statute text is paraphrased.

##### (1) Table

| Source | Fetched | URL(s) | Claims checked and result |
|---|---|---|---|
| S113 PTM057100 | yes | gov.uk/.../ptm057100 (updated 30 Nov 2026 shown) | line 681: taper £1 per £2, adjusted income over £260,000, rounded down, floor £10,000 - OK. line 681: high-income = AI > £260,000 and TI > £200,000 - OK. line 683: employer contributions stay in adjusted income (Step 4 subtracts only member contributions, employer/former employer excluded) - OK (page gives steps; the "employer stays in" is an inference from them, which the spec also states). line 691: alternative allowance under taper = tapered allowance less MPAA amount, nil at minimum (nil for 2020-21 onwards) - OK. line 874 Q27(b): threshold income deducts gross relief-at-source contributions - OK. line 682 salary sacrifice "on or after 9 July 2015" (page: after 8 July 2015) - OK. |
| S114 FA 2004 s.227B | yes | legislation.gov.uk/ukpga/2004/12/section/227B and /data.xml | line 688: MPAA test £10,000 for money purchase inputs, s.227B(1)(b) - OK. line 689: (1) = (money purchase excess over £10,000) + (DB excess over alternative AA) - OK. line 689/875: (2) formula AA - £10,000 in the XML, where-clause defines X as annual allowance for the year (ss.228(1), 228A); substituted by FA 2021 Sch 5 paras 13(2) and 25(1) from 1.8.2022 - OK; so £50,000 at £60,000 - OK. line 795: £10,000 MPAA figure - OK. (Image form of formula not viewed: XML only.) |
| S115 FA 2004 ss.188-190 | yes | .../section/188, /189, /190 | line 670: s.188(1) relevant UK individual - OK; s.189(1) (relevant UK earnings; UK resident at some time; resident in prior 5 years and when joined; overseas Crown) and s.189(2) earnings list (employment income, trading income, patent income) - OK. line 671: s.190(1)-(2),(4) limit = relevant UK earnings, basic amount £3,600 - OK; s.191(7) cross-reference (s.190(3)) - OK. line 672 and 761: s.188(3)(a) contributions after 75 not relievable - OK. line 673: s.188(3)(b) employer contributions not relievable - OK. |
| S116 gov.uk pension tax relief | yes | gov.uk/tax-on-your-private-pension/pension-tax-relief | line 671: £2,880 with no earnings, 20% relief at source - OK. (£3,600 does not appear on the page; the spec derives it, and says so - OK.) |
| S117 gov.uk annual allowance | yes | gov.uk/tax-on-your-private-pension/annual-allowance | line 680: DC = total paid by you or someone else such as employer; DB = increase - OK. line 696: carry forward from previous 3 tax years - OK. line 699: charge paid through Self Assessment or scheme - OK. Taper limits £200,000/£260,000 shown - OK. Page gives "£60,000 this tax year", no year named (as §0 says) - OK. |
| S118 ITEPA 2003 s.308 | yes | legislation.gov.uk/ukpga/2003/1/section/308 | line 673: employer contributions to registered scheme give no income tax liability on the employee's earnings - OK. |
| S119 NIC (Employer Pensions Contributions) Act 2026 | yes | legislation.gov.uk/ukpga/2026/15/enacted | line 705, 793: from 2029-30; regulations may treat salary-sacrifice pension amounts above a limit as earnings; first regulations set limit £2,000 (s.1(4), s.2(4)) - OK. line 705: "new SSCBA 1992 s.4(6A)-(6D)" - MISMATCH (Act inserts (6A) to (6E); the £2,000 requirement is in s.1(4)/s.2(4), not in the new subsections). §0 date 29 April 2026 and c.15 - OK. |
| S120 ITA 2007 ss.55B, 55C | yes | .../section/55B ; /section/55C and 55C /data.xml | line 727: transferable amount 10% of PA, s.55B(4)(b); rounded up to multiple of £10, (5); £1,260 at £12,570 - OK. giver's allowance reduced (6) - OK. reduction = appropriate percentage of transferable amount, (1),(3); basic rates 20% - OK. line 728: s.55B(2)(b) list of 13 rates - OK (basic, property basic, default basic, savings basic, dividend nil, Scottish basic, Scottish below basic, Scottish intermediate, Welsh basic, Welsh property basic, dividend ordinary, savings nil, starting rate for savings); property rates from 2027-28 - OK; (2)(ba) dividend upper/additional condition - OK (spec cites it under s.55B(2), subsection is (ba)); residence s.56 and no MCA claim - OK. line 729: s.55C(1)(a),(b),(c) same 13 rates - OK; (2)-(3) hypothetical net income below PA - OK; (1)(d): XML reads that where the individual meets s.56 by reason of s.56(3), they must meet the condition in (2). So the spec's reading (income test applies only to the s.56(3) route) matches the XML - OK. line 730: s.55B(7) death - OK. line 731: FA 2026 adds property rates from 2027-28 - OK. line 874 Q29(b) - OK (consistent with XML). |
| S121 gov.uk Marriage Allowance | yes | gov.uk/marriage-allowance | line 727: £1,260 transferable, saving up to £252 - OK. line 728: receiver £12,571 to £50,270; Scotland £12,571 to £43,662 - OK. line 729: giver's income normally below PA (£12,570) - OK. |
| S122 ITTOIA 2005 ss.274A, 274AA | yes | .../section/274A ; /section/274AA and /data.xml | line 738: tax reduction in place of deduction (s.274A(1)); amount = rate x actual amount, AA x PBR (s.274AA(5)); AA = lower of relievable amount (incl. carried forward) and adjusted profits (s.274AA(2)), scaled down pro rata if total exceeds adjusted total income (s.274AA(3), formula ATI/S x L; for one business equals the lowest of three) - OK; ATI = net income excluding savings and dividends less Step 3 allowances (s.274AA(6)) - OK; rate BR to 2026-27, PBR from 2027-28 (FA 2026 Sch 1 para 40) - OK; carry forward s.274AA(4) - OK. |
| S123 HMRC property allowance | yes | gov.uk/guidance/tax-free-allowances-on-property-and-trading-income | line 740: £1,000 or less fully relieved; above that deduct £1,000 instead of expenses, no loss; cannot use with finance-cost relief or Rent a Room - OK. Updated 8 May 2019 - OK. |
| S124 gov.uk NI how much you pay | yes | gov.uk/national-insurance/how-much-you-pay | line 748: Class 1 8% on £242-£967 weekly, 2% above (2026/27) - OK. Class 4 6% on £12,570-£50,270, 2% above - OK. Page has no 2027/28 figures (spec cites S33/S32 for those). |
| S125 FA 2025 s.7 | yes | legislation.gov.uk/ukpga/2025/8/section/7 | line 638: main CGT rates 18% and 24% for individuals; residential-property rate provisions (s.1H(1A) etc.) removed; s.7(3) effect for disposals on or after 30 October 2024 - OK. |
| S126 DWP call for evidence | yes | gov.uk/government/calls-for-evidence/third-state-pension-age-review-independent-report-call-for-evidence | line 518, 868: call ran 18 August to 24 October 2025, closed - OK. (The page does not say the review started in July 2025; the spec does not cite S126 for that.) |

##### (2) MISMATCH details

1. uk.md line 705 (§15.6), S119 section/subsection reference.
   - Old: `[S119 ss.1–2, new SSCBA 1992 s.4(6A)–(6D)]`
   - New: `[S119 ss.1–2, new SSCBA 1992 s.4(6A)–(6E); the £2,000 first limit is s.1(4) and s.2(4)]`
   - Reason: the Act inserts subsections (6A) to (6E); the requirement that the first regulations set the limit at £2,000 is in s.1(4) (GB) and s.2(4) (NI) of the Act. Minor; the figures are right. The "(6E)" content was not described by the summariser; check it if the correction matters.

##### (3) UNCLEAR

None. (uk.md Q29(b) stays open for the lead as a legal-reading question, but the XML of s.55C(1)(d) supports the spec's reading.)

##### (4) Dagger verdicts (items citing S113-S126)

- §14.1 Rates and annual exempt amount (S125): OK. s.7(3) and the removal of the residential rates confirmed.
- §15.2 The annual allowance (S113, S117): OK. £260,000, £200,000, £10,000, £1-for-£2, rounding down, 3-year carry forward, what counts all confirmed.
- §15.3 MPAA test in full (S113, S114): OK apart from nothing; X - £10,000, £10,000 money purchase test, taper interaction confirmed. The "Source conflict" item cites S54 (outside my range).
- §16.3 Marriage Allowance (S120, S121): OK. 10%/£10 rounding, £1,260, £252, the 13-rate list, s.55B(7) and s.55C(1)(d) reading confirmed.
- §14.3 Property sales: cites no S113-S126 source (nothing to check).
