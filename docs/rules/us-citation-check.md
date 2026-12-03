# US rule spec: citation check record

Issue #70. Citation Checker pass (docs/07 §16.2) over `docs/rules/us.md` (PRs #64 and #68), run on 2026-12-03. Every source S1 to S88 in us.md §0 was opened by the checkers, except S86. Nothing is taken from memory, and no commercial or secondary source was used. The checkers did not trust us.md's wording. The work was split over eight helper checkers (S1-S11, S12-S25, S26-S33, S34-S46, S47-S59, S60-S67, S68-S79, S80-S88); the records below are theirs, and the Citation Checker merged them, applied the fixes and wrote this summary.

## Method and limits

- **Verbatim.** S1, S2, S12-S46, S53, S60-S67, S70-S79 and S80-S85, S87, S88 were read as raw text: irs.gov PDFs with `pdftotext`, LII and state pages as raw HTML with tags stripped, eCFR through its renderer API, the Census spreadsheet from its sheet XML.
- **Through a summariser (paraphrase, with short quotes).** S3 and S4 (WebFetch); S47-S52, S54-S56, S58, S59 (law.cornell.edu through WebFetch, in consecutive quoted segments, in statutory order, not a raw download); S68 and S69 (nysenate.gov blocked automated requests with a Cloudflare 403, so both were read through WebFetch only; every rate, band limit and base amount was compared number by number).
- **Another official copy.** S57 (20 CFR 404.2) was read on govinfo.gov (CFR 2024 edition, revised 1 April 2024), because ecfr.gov redirected to a block page; the "eCFR current" edition is unconfirmed. All other regulations came from the ecfr.gov renderer.
- **Official Code copy not available.** On 2026-12-03 uscode.house.gov returned 404 ("temporary format") and govinfo.gov returned 502 for the Code sections tried. So every US Code claim was checked against law.cornell.edu, the same copy the author used. That is us.md Q15, restated as Q42.
- **ssa.gov** is not cited anywhere in us.md, as the author said; nothing was fetched from it.
- The S4 page was read only to its first 100,000 characters, as us.md says.

## Summary

- Sources: 88. Fetched: 87. NOT FETCHED: 1 (S86, Texas Constitution Art. 8 §24-a: statutes.capitol.texas.gov is a script viewer that returns an empty shell, and the tlc.texas.gov copy returned 404; a non-official mirror was not used).
- Claims checked: about 500 returned OK (the checkers' own tallies, which are approximate; S60-S67 were not itemised by count).
- MISMATCH: 10, all fixed in us.md (list below). None changes a figure of tax; fix 7 changes an effective date.
- UNCLEAR: 18 items from the checkers, merged into 8 new §9 questions, Q35 to Q42.
- NOT FETCHED: 1.

## MISMATCHes fixed in us.md

Line numbers are those before the fixes.

1. L132, §1.2 table, the 59½ row (S18 §457(d)(1)(A)(i)): a governmental 457(b) is a calendar-year test ("the calendar year in which the participant attains age … 59½"), as §4.3 already says. 457(b) removed from the row, and a new row added.
2. L208, §3.3 (S28): the Tax Table has $50 bands only from $3,000 of taxable income up. Reworded.
3. L475, §11.1 (S40): §414(v)(6)(A)(iii) is only the 457 plan; the cite is now (A)(i)-(iii) with (v)(7)(C).
4. L476, §11.1 (S38): a phrase was quoted that is not source text. Replaced with the source's wording on the 2026 good-faith rule and the transition period ("generally ends on Dec. 31, 2025").
5. L504, §11.5 (S46): the SIMPLE employer rule omitted the lower-match election (not below 1%), the larger-employer 4% and 3% election, and the pay limits. Added with pin cites; what the warning compares against is left as Q37(d).
6. L680, §12.7 (S47): the married-filing-separately zero base applies only if the spouses lived together at any time in the year [§86(c)(2)(C)]. Reworded.
7. L783, §15.2 (S52): Pub. L. 119-21's §36B amendments have different effective dates: 2027 for §71301, 2026 for §71302 and §71305, 2028 for §71303, plan years after 2025 for §71304. "From 2027" was wrong for the advance-payment limit. Rewritten with the notes cited. The 400% ceiling statement stands.
8. L96, L972, L99, §0 S70, S73 (S70, S73): the 2025 IT-201-I has no line 27 instruction (now "lines 26, 29"); the rule on each spouse's income and losses worked out separately is on PA-40 instructions p. 7, not p. 6.
9. L105, §0 S79: the page returned HTTP 200 on 2026-12-03 (the 404 was for the Ohio 2026 booklet). The row now says so and that it covers 2005-2025 only. The conclusion that there is no 2026 table stands.
10. L150, §2.2 (S9): "treated as running to the same end" is not statutory wording; §6013(a)(2) allows a joint return where the years "end on different days because of the death". Reworded.

Also updated, not mismatches: the §0 rows S84, S85, S87, S88 and the "Confirmed how" cells for Alaska, Florida and South Dakota (and Nevada) said "search excerpt only / not opened"; all were opened in full today, and the rows now say so. The S86 row says it was not opened and points to Q41.

## UNCLEAR items, added to us.md §9

Q35 (S26, S29 wording: "dependent" child; MAGI foreign exclusions). Q36 (§72(t)(10), the §401(k)(2)(B)(i) list, §1014 basis of jointly held assets). Q37 (§414(v)(5)(B), "one employer" in §415(c), §223(b)(8), what the SIMPLE warning compares). Q38 (§416(l)(2) says age 62, not the month). Q39 (the income year for IRMAA is from S58, not CMS; California senior credit is inferred). Q40 (NY $20,000 exclusion and lump sums; Ohio schedule base $2,394.32 against $2,375.63; S68 revision date). Q41 (Washington carry-forward and per-individual $1M; Nevada constitution cite; RCW 82.87.020; Texas not fetched). Q42 (no official Code copy).

## Dagger (†) verdicts, for the lead's reading

| Item | Verdict | Note |
|---|---|---|
| §1.2 Ages the rules turn on | OK after fix | Fix 1 (457(b) calendar year). The 65 rows (S7, S8, S26, S27, S29) match. |
| §2 Filing status | OK | Fix 10 is wording only. Q35(a) on "dependent". |
| §3.2 Rate schedules, 2026 and 2027 | OK | Every band limit and base amount matches S1 and S2, number by number. S2 §1 still reads "[Release Date, 2026]" (Q4 stands). |
| §3.3 Indexing, rounding, Tax Table | OK after fix | Fix 2. The $2,562 example is right. |
| §3.4 Standard deduction | OK | |
| §3.5 Gains and dividends: worksheet | OK | The step-to-line mapping to the QDCG worksheet is right. |
| §3.6 Deduction for seniors | OK | Q35(b) wording. |
| §3.7 NIIT | OK | $250,000 and $200,000, not indexed. |
| §4.3 Access: 59½, Rule of 55, 457(b) | OK | Q36(a), (b) are wording. |
| §4.4 Roth before 59½ | OK | |
| §5.1 Applicable age, born in 1959 (Q1) | OK | The statute quote is verbatim; S22 (b)(2)(v) is "[Reserved]". |
| §5.2 How much | OK | All 49 Uniform Lifetime Table entries match S24, compared by script. |
| §5.3 First-year timing, §5.4 Roth conversions | OK | |
| §6 On death | OK | Q36(c) on §1014. |
| §11.1 Elective deferrals | OK after fix | Every figure matches S34 and S35. Fixes 3 and 4. Q37(a). |
| §11.2 The 415(c) limit | OK | Q37(b) on "one employer". |
| §11.4 IRAs | OK | |
| §11.6 HSA | OK | Q37(c) on §223(b)(8). |
| §12.2 Full retirement age by year of birth | OK | Both tables re-derived row by row from §416(l) and the attainment rule. |
| §12.3 Claiming before full retirement age | OK | 5/9, 5/12, 36 months, rounding. Q38 on line 632. |
| §12.4 Delayed credits, §12.6 Widow(er)'s benefit | OK | |
| §12.7 Provisional income | OK after fix | Fix 6. Thresholds, formulas and the $19,600 example check. |
| §13.1 Capital losses, §13.2 §121 exclusion | OK | An observation: §13.1's ATI formula omits the §151 deduction that §1212(b)(2)(B)(ii) includes; left as is. |
| §15.2 ACA premium tax credit | OK after fix | Fix 7. The 400% ceiling, 9.96% and the Rev. Proc. 2025-25 table check. |
| §16.2 IRMAA | OK | Every threshold and premium in S60 and S61 matches, both years. Q39(a). |
| §17.1 Cut-off and population | OK | Totals, shares and ranks recomputed from S62-S64. |
| §17.3 Washington (and 2028 income tax row) | OK | Rates, $250,000, $278,000 (2025), $290,000 (2026) match. Q41. |
| §17.3 No-tax states | OK except Texas | AK, FL, NV, SD, TN OK; TX not verified (S86 not fetched). |
| §17.4 California | OK | All 16 bracket bounds, credits and BHST match. Q39(b). |
| §17.5 New York: rates, supplemental tax, exclusion | OK | Rates read through a summary only (S68); the 2025 official schedule on S70 p. 33 has the same bounds; a verbatim re-read of S68 is advisable. Q40(a). |
| §17.6 Pennsylvania | OK after fix | Fix 8. |
| §17.7 Illinois | OK | Read verbatim from Pub. 120 and the IL-1040 instructions. |
| §17.8 Ohio | OK after fix | Fix 9. Q40(b) is a real inconsistency in the source. |

## Notes with no change made

- S2 has no mention of the senior deduction, as the spec says.
- The NY 2033 tables (joint 8.82% over $2,155,350; single over $1,077,550) were seen in a summary and partly answer Q30; a Verifier should re-read them.
- Ohio joint filing credit amounts are on S78 p. 29 (maximum $650).
- §408A(c)(3)(A) applies the $10,000 phase-out to a married individual filing separately too; us.md states joint only (matters only if married filing separately is modelled).
- us.md status sentences near lines 519, 530, 562 and 563 ("was not read") are now stale: §219(c), §219(g)(5), §223(b)(4) and (5) were read and support the spec's proposals.
- S24: "applicability paragraph" is (f)(1).

## Records by source

Each block is the record written by the checker who read those sources. Line numbers in the blocks are us.md line numbers before the fixes.


### Citation check record: sources S1 to S11 (docs/rules/us.md, issue #70)

Checked 2026-12-03 in worktree RetireCraft-wt/70-us-citation-check (read-only). Line numbers are us.md lines.

#### Method

I read the Conventions (lines 1-20) and the section 0 table, then grepped us.md for every `S1` to `S11` (word-bounded) and read the text around each hit (lines 123-273, 730, 1147-1155). I opened each source myself today. The two revenue procedures (S1, S2) were fetched with WebFetch, which returned the raw PDF bytes; I converted them with `pdftotext -layout` and read every table number by number against us.md (verbatim read, no summariser). All the statutes (S5 to S11) were fetched as raw HTML with `curl` from law.cornell.edu (LII, the host the spec cites) and converted to text locally, so I read the statutory text verbatim, not through a summariser. uscode.house.gov still returns "Page Not Found / temporary format" (HTTP 404) for sections 63, 151 and 1411, and govinfo.gov returned HTTP 502 for the USCODE html pages, so I could not compare LII with an official US Code copy (open item for spec Q15, see UNCLEAR U1). The two web pages (S3 news release, S4 IRB 2026-48) were read through WebFetch, whose small model returns quotes (each at most 125 characters) plus paraphrase; I marked below which parts were quoted. No commercial or secondary site and no memory was used. The 2027 figures were read in S2 (the PDF), and S3 independently agrees with S2 on every figure it gives (brackets, standard deductions).

#### Per-source tables

##### S1 Rev. Proc. 2025-32 (https://www.irs.gov/pub/irs-drop/rp-25-32.pdf)
Fetched: yes. Copy read: that URL, raw PDF through pdftotext. Verbatim.

| Claim (us.md line) | Result |
|---|---|
| l123 figures apply to "taxable years beginning in" 2026 (§4.01 and §4.14 open "For taxable years beginning in 2026") | OK |
| l177 / l182-187 Table 1 MFJ 2026, every band and base ($24,800 / $2,480; $100,800 / $11,600; $211,400 / $35,932; $403,550 / $82,048; $512,450 / $116,896; $768,700 / $206,583.50) and "Surviving Spouses" in the title | OK |
| l189 / l194-199 Table 3 single 2026, every band and base ($12,400 / $1,240; $50,400 / $5,800; $105,700 / $17,966; $201,775 / $41,024; $256,225 / $58,448; $640,600 / $192,979.25) | OK |
| l145 Table 3 title "Unmarried Individuals (other than Surviving Spouses and Heads of Households)" | OK |
| l202 §2.01: Pub. L. 119-21 §70101 amends §1(j), tables permanent, the seven rates remain | OK |
| l213-216 §4.14 2026: joint $32,200; single $16,100; additional $1,650; unmarried $2,050 | OK |
| l230-233 §4.03 2026: zero-rate joint $98,900, "All Other Individuals" $49,450; 15% joint $613,700, other $545,500 | OK |
| l155 §4.01 Table 1 and §4.14 give QSS the joint table and joint standard deduction | OK |
| l249 joint zero-rate $98,900 versus 12% band top $100,800 | OK |

##### S2 Rev. Proc. 2026-35 (https://www.irs.gov/pub/irs-drop/rp-26-35.pdf)
Fetched: yes. Raw PDF through pdftotext. Verbatim.

| Claim (us.md line) | Result |
|---|---|
| l123 "taxable years beginning in" 2027 (§3.01, §3.15 open so) | OK |
| l182-187 Table 1 MFJ 2027 (all six bands and bases, e.g. $25,600 / $2,560.00; $104,050 / $11,974.00; $218,250 / $37,098.00; $416,650 / $84,714.00; $529,100 / $120,698.00; $793,650 / $213,290.50) | OK |
| l194-199 Table 3 single 2027 ($12,800 / $1,280.00; $52,025 / $5,987.00; $109,125 / $18,549.00; $208,325 / $42,357.00; $264,550 / $60,349.00; $661,375 / $199,237.75) | OK |
| l213-216 §3.15 2027: $33,200; $16,600; $1,700; $2,100 | OK |
| l230-231 §3.03 2027: joint $102,100 / $633,600; all other $51,050 / $563,200 | OK |
| l28, l203, l1150 §1 still reads "as in effect on [Release Date, 2026]" | OK (printed twice in §1, as the placeholder) |
| l259 Rev. Proc. 2026-35 does not list the senior deduction | OK (searched the full text for "senior", "151(d)(5)", "70103": no hits) |
| §0 row lists "§4.01"; in this PDF §4.01 is "Effective Date, General Rule" (applies to taxable years beginning in 2027) | OK as a source row (used for scope only) |

##### S3 IRS news release IR-2026-133 (URL in §0)
Fetched: yes, at the cited URL. Read through WebFetch; the release number, date, Rev. Proc. number, bracket figures, standard deduction figures and the "personal exemption ... senior deduction" sentence came back as quotes/verbatim figures; the row labels were the summariser's.

| Claim | Result |
|---|---|
| l29, l203 IR-2026-133, 5 Nov 2026, announces Rev. Proc. 2026-35 | OK |
| l203 the release gives the same 2027 bracket figures as S2 (single over $12,800 / $52,025 / $109,125 / $208,325 / $264,550 / $661,375; joint over $25,600 / $104,050 / $218,250 / $416,650 / $529,100 / $793,650; standard deduction $33,200 / $16,600) | OK |
| l259 quote "does not include the senior deduction" (page: "The personal exemption described here does not include the senior deduction added by the WFTC.") | OK |

##### S4 IRB 2026-48 (https://www.irs.gov/irb/2026-48_irb)
Fetched: yes; first 100,000 characters of the page only (the spec says the same). WebFetch quotes.

| Claim | Result |
|---|---|
| l30, l203 IRB 2026-48 dated November 23, 2026 | OK |
| l30, l1150 Highlights say Rev. Proc. 2026-35 "as in effect on November 5, 2026", at page 988 | OK |

##### S5 26 U.S.C. §1 (law.cornell.edu/uscode/text/26/1)
Fetched: yes; raw LII HTML, verbatim.

| Claim (us.md line) | Result |
|---|---|
| l168 qualified dividends are in "adjusted net capital gain" per (h)(3)(B) | OK ((h)(3)(B) "qualified dividend income (as defined in paragraph (11))") |
| l226 (h)(3): net capital gain less 28%-rate and unrecaptured §1250 gain, plus qualified dividends | OK |
| l226 (h)(1)(A)-(D): ordinary part at ordinary rates, adjusted net capital gain at 0%, 15%, 20% against two limits | OK |
| l226 (j)(5)(A)-(B): "maximum zero rate amount", "maximum 15-percent rate amount" | OK |
| l226 (j)(5)(C): indexed using 2017 base, rounded down to $50 | OK |
| l226 (j)(5)(B)(i)(III): single zero-rate limit is half the joint one | OK |
| l202 (j)(1) and credits: Pub. L. 119-21 §70101 made the tables permanent | OK (credit "§ 70101(a), (b)"; (j)(1) now "taxable year beginning after December 31, 2017"; heading "beginning after 2017") |
| l206 cost-of-living adjustment per (f)(2)(A), (f)(3), (f)(6) on C-CPI-U; twelve months to 31 August; preceding year | OK ((f)(3)(A)(i) preceding calendar year; (f)(6)(B) average of the 12 months ending August 31) |
| l206 base year 2016, but 2017 for the end of every band above 12% and the start of every band above 22% | OK ((j)(3)(B)(i) verbatim: "any rate bracket higher than 12 percent ends and at which any rate bracket higher than 22 percent begins") |
| l206 rounding down to $50; $25 for single filers | OK ((f)(7)(A); (j)(3)(B)(ii) applies (f)(7)(B) to "any unmarried individual other than a surviving spouse or head of household") |
| l218 (f)(7)(A) rounds the §63(c)(4) increases to $50 | OK ((f)(7)(A) names section 63(c)(4)) |

##### S6 26 U.S.C. §2(a) (law.cornell.edu/uscode/text/26/2)
Fetched: yes; raw LII HTML, verbatim.

| Claim | Result |
|---|---|
| l155 QSS: spouse died in either of the two preceding years ("two taxable years immediately preceding"); not remarried; could have filed jointly for the year of death; keeps up a home that is the main home of a dependent son, stepson, daughter or stepdaughter, paying over half the cost | OK ((a)(1)(A)-(B), (a)(2)(A)-(B)) |
| l1155 needs a dependent child, §2(a)(1)(B) | OK |

##### S7 26 U.S.C. §63 (law.cornell.edu/uscode/text/26/63)
Fetched: yes; raw LII HTML, verbatim.

| Claim | Result |
|---|---|
| l14 taxable income for a non-itemiser is AGI less the standard deduction and the other deductions in §63(b) | OK ((b)(1)-(8)) |
| l15 rounding of §63(c)(7) increases down to $50 | OK ((c)(7)(B)(ii) "rounded to the next lowest multiple of $50") |
| l130 "has attained age 65 before the close of the taxable year" | OK ((f)(1)(A) "if he has attained age 65 before the close of his taxable year"; the quoted text drops "his" for "the"; the spec marks it as a paraphrase-quote, not a verbatim one) |
| l218 standard deduction = basic + additional [(c)(1)] | OK |
| l218 joint is 200% of the single amount [(c)(2)(A)] | OK |
| l218 single amount $15,750, indexed after 2025, rounded down to $50 [(c)(7)] | OK ((c)(7)(A)(ii) $15,750; (B)(ii) "taxable year beginning after 2025"; effective-date note §70102(c): taxable years beginning after December 31, 2024, so "from 2025" is right) |
| l218 additional amount $600, or $750 if not married and not a surviving spouse [(f)(1), (f)(3)]; for the spouse on the same test | OK ((f)(1)(B) adds a condition tied to §151(b) that the spec leaves out; no effect on the model) |
| l218 indexed per [(c)(4)] | OK ((c)(4) covers "subsection (f)") |
| l220 blindness gives the same addition [(f)(2)] | OK |
| l258 §63(b)(2) "the deduction for personal exemptions provided in section 151" | OK (verbatim) |

##### S8 26 U.S.C. §151 (law.cornell.edu/uscode/text/26/151)
Fetched: yes; raw LII HTML, verbatim.

| Claim | Result |
|---|---|
| l130 (C)(ii): qualified individual has attained 65 before the close of the year | OK |
| l253 deduction for taxable years beginning before 1 January 2029 [(d)(5)(C)(i)] | OK |
| l253 effective for taxable years beginning after 31 December 2024 (note to §70103(c)) | OK (verbatim note) |
| l254 $6,000 per qualified individual; spouse on a joint return on the same test | OK |
| l255 reduced by 6% of MAGI above $75,000 ($150,000 joint) [(C)(iii)(I)]; gone at $175,000 / $250,000 | OK (the statute reduces "the $6,000 amount", so each qualified individual's amount falls by 6% of the excess; the 12% for two people is the spec's reading and is consistent with the text) |
| l256 MAGI is AGI plus foreign exclusions [(C)(iii)(II)] | OK (§§911, 931, 933) |
| l257 valid SSN for each qualified individual [(C)(iv)]; married taxpayer must file jointly [(C)(v)] | OK |
| l259 $6,000, $75,000, $150,000 fixed in the statute (not indexed) | OK (no inflation language in (C)) |
| l263 / l1147 cites §151(d)(5)(C) for the end in 2029 | OK |

##### S9 26 U.S.C. §6013(a) (law.cornell.edu/uscode/text/26/6013)
Fetched: yes; raw LII HTML, verbatim.

| Claim | Result |
|---|---|
| l144 "A husband and wife may make a single joint return" | OK |
| l150 joint return for the year of death; unless the survivor remarries before the close of the year [(a)(2)] | OK (see nit N1) |
| l150 who signs: executor, or survivor if none is appointed [(a)(3)] | OK |

##### S10 26 U.S.C. §7703(a) (law.cornell.edu/uscode/text/26/7703)
Fetched: yes; raw LII HTML, verbatim.

| Claim | Result |
|---|---|
| l149 marital status is determined at the close of the year, but at the time of death if the spouse dies during the year [(a)(1)] | OK |

##### S11 26 U.S.C. §1411 (law.cornell.edu/uscode/text/26/1411)
Fetched: yes; raw LII HTML, verbatim.

| Claim | Result |
|---|---|
| l266 3.8% of the lesser of NII and MAGI over the threshold [(a)(1)] | OK |
| l267 threshold $250,000 joint or surviving spouse; $200,000 other; $125,000 married filing separately [(b)] | OK |
| l267 not indexed ("contains no adjustment") | OK (searched the whole section: no "cost-of-living", "inflation" or "indexed") |
| l268 NII definition [(c)(1)] | OK (the spec writes "outside an active trade or business"; the statute also taxes income from passive businesses and trading businesses; fine as a gloss, the spec itself assumes rental is passive at l271) |
| l268 excludes distributions from §401(a), 403(a), 403(b), 408, 408A, 457(b) plans [(c)(5)] | OK (verbatim list) |
| l269 MAGI = AGI plus the foreign-exclusion adjustment [(d)] | OK (§911) |
| l730 an excluded §121 gain is not NII because "not in gross income" [(c)] | OK ((c)(1)(A)(iii) counts net gain only "to the extent taken into account in computing taxable income") |

#### Counts (claims checked, as the rows above)

| Source | Claims | OK | MISMATCH | UNCLEAR | NOT FETCHED |
|---|---|---|---|---|---|
| S1 | 9 | 9 | 0 | 0 | 0 |
| S2 | 7 | 7 | 0 | 0 | 0 |
| S3 | 3 | 3 | 0 | 0 | 0 |
| S4 | 2 | 2 | 0 | 0 | 0 |
| S5 | 11 | 11 | 0 | 0 | 0 |
| S6 | 2 | 2 | 0 | 0 | 0 |
| S7 | 10 | 10 | 0 | 0 | 0 |
| S8 | 9 | 9 | 0 | 0 | 0 |
| S9 | 3 | 3 | 0 | 0 | 0 |
| S10 | 1 | 1 | 0 | 0 | 0 |
| S11 | 7 | 7 | 0 | 0 | 0 |
| Total | 64 | 64 | 0 | 0 | 0 |

(The two tables in S1 and S2 are counted as one row each in their lists above; every band and base amount in them was compared individually.)

#### MISMATCH details

None.

Optional nits (not mismatches; no fix needed unless the lead wants tighter wording):
- N1, l150: "the deceased's taxable year being treated as running to the same end" is not statutory wording. §6013(a)(2) says the joint return may be made "if such taxable years begin on the same day and end on different days because of the death of either or both". Suggested wording if wanted: replace "the deceased's taxable year being treated as running to the same end" with "even though the deceased's taxable year ends earlier because of the death".
- N2, l130: the quoted phrase "has attained age 65 before the close of the taxable year" is §63(f)(1)(A) with "his taxable year" and §151(d)(5)(C)(ii) with "the taxable year" (the latter reads "has attained age 65 before the close of the taxable year" verbatim), so the quote is verbatim from S8 (C)(ii) and near-verbatim from S7. No change needed.

#### UNCLEAR

- U1 (question for the lead, about spec Q15, not a claim defect): no official US Code copy could be read today. uscode.house.gov returns HTTP 404 "Page Not Found ... temporary format" for §63, §151 and §1411, and govinfo.gov USCODE pages returned HTTP 502. The statutory claims for S5 to S11 are therefore checked against LII only, which is the copy the spec itself used. Is LII sufficient for the Citation Checker's sign-off, or should these wait for uscode.house.gov?
- U2 (informational): S4 was read only to its first 100,000 characters, as in the spec; the full text of Rev. Proc. 2026-35 in the bulletin was not compared with the irs.gov PDF. The figures were read in S2 and S3, which agree.

#### † item verdicts (items whose citations fall wholly or partly in S1 to S11)

| † item | Verdict | Note |
|---|---|---|
| §1.2 Ages the rules turn on (l127), the 65 row | OK | The S7 and S8 parts verified; the S26, S27, S29 parts are for other checkers. |
| §2 Filing status (l141 to 158) | OK | S1, S6, S9, S10 parts verified; N1 is an optional wording nit. S26 parts not mine. |
| §3.2 Rate schedules 2026 and 2027 (l176) | OK | Every band limit and base tax in both tables matches S1 and S2 for MFJ and single; spec's own arithmetic check (l201) also holds. |
| §3.3 Indexing, rounding, Tax Table (l205) | OK | S5 parts verified; the Tax Table paragraph (l208) cites S28, not mine. |
| §3.4 Standard deduction and addition for age (l210) | OK | All eight figures match S1 and S2; S7 rules match. |
| §3.5 Long-term gains and qualified dividends (l225) | OK | S1, S2, S5 parts verified, including both limits tables; the worksheet steps (S28) are not mine. |
| §3.6 Temporary deduction for seniors (l252) | OK | S8 verbatim, S2 and S3 "not indexed / personal exemption" statements verified; S27, S28, S29 parts are for others. |
| §3.7 Net investment income tax (l265) | OK | S11 verified; the S30 threshold cross-check is not mine. |
| §4.3, §4.4, §5, §6, §11 to §19 † items | not in my sources | They cite none of S1 to S11 (§13.2 l730 cites S11 and checks OK). |

#### Scratch material
Local text copies of the sources are in `C:/Users/carey/AppData/Local/Temp/claude/cbbeec08fe77c767/2393498b-70ef-4315-9006-86aa72692662/scratchpad/dl/` (s1.txt, s2.txt) and `.../scratchpad/s11/` (t1.txt, t2.txt, t63.txt, t151.txt, t6013.txt, t7703.txt, t1411.txt).

### Citation check, S12 to S25 (us.md, issue #70)

Checked 2026-12-03 against docs/rules/us.md in worktree 70-us-citation-check. Read-only; no repo file changed.

#### Method

Every source was read verbatim, not through a summariser. I first tried WebFetch on law.cornell.edu, which returns only short paraphrased excerpts and truncates long pages, so I did not rely on it for any verdict. I then downloaded the full HTML with curl (browser user agent) and stripped tags, so every quote below comes from the page text itself. Statutes (S12-S21): the LII pages named in the §0 table (law.cornell.edu/uscode/text/26/<section>), full page text. I did not try uscode.house.gov or govinfo.gov, so the LII-versus-uscode.house.gov comparison the spec asks for in §9 Q15 is not done by me. Regulations (S22-S25): the eCFR renderer API (www.ecfr.gov/api/renderer/v1/content/enhanced/current/title-26?section=1.401(a)(9)-2 and the others), the current text, full section text; S22 ends with the amendment note "T.D. 10001, 89 FR 58907, July 19, 2024", matching the §0 edition. The Uniform Lifetime Table (S24) was compared by script, entry by entry, with the table in us.md §5.2 (49 entries, ages 72 to 120+): all 49 match. Claims were found by grepping us.md for S12 to S25 as whole words and reading the surrounding text.

#### Per-source tables

##### S12 26 USC 72(t) (LII, full page, verbatim)
| Claim (us.md line) | Result |
|---|---|
| 10% of the includible portion, "qualified retirement plan" per §4974(c) (321, 1101) | OK. (t)(1): "increased by an amount equal to 10 percent of the portion of such amount which is includible in gross income." |
| Exceptions: (i) 59½, (ii) beneficiary/estate after death, (v) separation after attaining 55 (323-326, 423, 447, 1037-1038) | OK; text matches. |
| Rule of 55 does not apply to an IRA, (t)(3)(A) (326) | OK. "(A)(v) and (C) of paragraph (2) shall not apply to distributions from an individual retirement plan." |
| 25% in the 2-year period after first participation, (t)(6) (307, 333) | OK. (t)(6)(A): 2-year period beginning on first participation, "25 percent" for "10 percent". |
| 457(b) amounts rolled in from a qualified plan treated as qualified, (t)(9) (329) | OK. (t)(9) covers amounts "transferred ... from a qualified retirement plan (as defined in section 4974(c))", which includes IRAs. The spec's "or IRA" is right. |
| Age-50 rule for qualified public safety employees, (t)(10) (327) | OK with a note: (t)(10)(A) substitutes "age 50 or 25 years of service under the plan, whichever is earlier" (so "age-50 rule" is shorthand). Paragraph (10) is also outside the §0 list for S12 ((t)(1), (2)(A), (3)(A), (6), (9)). See UNCLEAR U1. |
| Earnings withdrawn early bear the 10% since (t)(1) charges the includible part (352) | OK. |
| Table row 132: 59½ for "457(b) access" is "attains age 59½" with no half-year convention in any source | MISMATCH M1 (S18 side; see S18). |

##### S13 26 USC 4974 (verbatim)
| Claim | Result |
|---|---|
| Qualified retirement plan list: 401(a) trust, 403(a), 403(b), IRA account, IRA annuity (321) | OK. (c)(1)-(5). |
| 457(b) not in the (c) list (329) | OK. No (c) item covers 457(b). |
| 25% excise on the shortfall (397) | OK. (a), "25 percent" (substituted for 50 by Pub. L. 117-328 §302(a)). |
| "10% if corrected in time" (397, cited to S31) | Not my source; for the S31 checker: §4974(e) does give 10% if corrected within the "correction window". |

##### S14 26 USC 401 (verbatim)
| Claim | Result |
|---|---|
| (a)(9)(C)(v) quoted text, 73 and 75 clauses; 1959 birth falls under both (361, 371, 1045, 1144) | OK. (I): "attains age 72 after December 31, 2022, and age 73 before January 1, 2033, the applicable age is 73." (II): "attains age 74 after December 31, 2032, the applicable age is 75." Arithmetic check: born 1959 attains 72 in 2031, 73 in 2032, 74 in 2033, so both clauses apply. |
| RBD = 1 April after the later of the age year and the retirement year; 5% owner of a non-governmental plan uses the age year only (372) | OK. (C)(i); (C)(ii)(I) 5% owner; (C)(iv) says (ii) and (iii) do not apply to a governmental or church plan. |
| Surviving spouse election: distributions not required before the employee would have reached the applicable age, (a)(9)(B)(iv) (425) | OK. (B)(iv)(II). |
| 401(k)(2)(B)(i): no distribution before severance, death, disability, hardship, or 59½ in a profit-sharing or stock bonus plan (331, 1163) | OK, not exhaustive. The statute list also has "(II) an event described in paragraph (10)" (plan termination), qualified reservist distributions and others. The spec's sentence reads as a full list. See U2. |

##### S15 26 USC 402A (verbatim)
| Claim | Result |
|---|---|
| (d)(2): Roth 401(k) qualified = five-tax-year period and 59½, death or disability (303) | OK. (d)(2)(A) takes the §408A(d)(2)(A) meaning without clause (iv); (d)(2)(B) is the 5-taxable-year period. |
| (d)(4): §72 applied separately to the designated Roth account (303, 353) | OK. |
| (d)(5): §401(a)(9)(A) does not apply to a designated Roth account (373) | OK. Text says "Notwithstanding sections 403(b)(10) and 457(d)(2)". |
| (c)(4)(A): in-plan rollover included in income, §72(t) does not apply (409) | OK. |
| (c)(4)(E): plan may allow transfer of amounts "not otherwise distributable" (409) | OK. |

##### S16 26 USC 408(d) (verbatim)
| Claim | Result |
|---|---|
| (d)(1): IRA distributions included in income under §72 (305, 314) | OK. |
| (d)(2): all IRAs one contract (305, 412) | OK. (d)(2)(A). |
| (d)(3)(E): required distributions can't be rolled over (410) | OK. |
| (d)(3)(G): a SIMPLE amount subject to §72(t)(6)(A) can be rolled only to another SIMPLE (411) | OK. |

##### S17 26 USC 408A(d) (verbatim)
| Claim | Result |
|---|---|
| (d)(1) qualified distribution excluded (308) | OK. |
| (d)(2)(A): 59½, death, disability (or qualified special purpose = first home); (d)(2)(B): 5-taxable-year period from first Roth IRA contribution (308) | OK. |
| (d)(4)(B) ordering: contributions first, then conversions FIFO (taxable part first), then earnings (308, 352, 1102) | OK. The ordering is stated for contributions and conversions; earnings come last by implication. |
| (d)(3)(A)(i)-(ii), (C): conversion included in income, §72(t) doesn't apply (409) | OK. |
| (d)(3)(B): rollover from an eligible retirement plan to a Roth IRA (409) | OK. |
| (d)(3)(F): 5-year §72(t) rule on converted amounts (352, 412) | OK. |
| Row 132: "59½" for Roth qualified distribution is "attains age 59½" (132) | OK. (d)(2)(A)(i): "on or after the date on which the individual attains age 59½." |

##### S18 26 USC 457 (verbatim)
| Claim | Result |
|---|---|
| (a)(1)(A): deferred amounts taxed when paid (304, 314, 568) | OK. |
| (d)(1)(A): plan may not pay before the calendar year of 59½ (governmental), severance, or unforeseeable emergency (329, 1163) | OK. (d)(1)(A)(i): "the calendar year in which the participant attains age 70½ (in the case of a plan maintained by an employer described in subsection (e)(1)(A), age 59½)". |
| Row 132 treats 457(b) access as "attains age 59½" with no counting rule (132) | MISMATCH M1. |

##### S19 26 USC 223(f) (verbatim)
| Claim | Result |
|---|---|
| (f)(1): tax-free if used exclusively for qualified medical expenses; (f)(2): otherwise income (309, 1108) | OK. |
| (f)(4): 20% additional tax; exceptions after disability, death, or reaching the §1811 (Medicare) age (309, 1103) | OK. (4)(A) "20 percent of the amount which is so includible"; (B) disability or death; (C) after "the age specified in section 1811 of the Social Security Act". |
| (f)(8)(A): spouse who is designated beneficiary treats the HSA as own (426, 440) | OK. |

##### S20 26 USC 1014(a) (verbatim)
| Claim | Result |
|---|---|
| Basis of property from a decedent = FMV at date of death, (a)(1) (310 no; 427, 732, 748) | OK as to the text. See U3 on the joint-owner reading at 427. |

##### S21 26 USC 1222(3) (verbatim)
| Claim | Result |
|---|---|
| Long-term gain = capital asset held "for more than 1 year" (170, 310) | OK. |

##### S22 26 CFR 1.401(a)(9)-2 (eCFR current, verbatim; amendment note T.D. 10001, 89 FR 58907, July 19, 2024)
| Claim | Result |
|---|---|
| (b)(1): RBD 1 April after the later of the applicable-age year and the year of retirement from the employer maintaining the plan (134, 361, 372, 1171) | OK. |
| (b)(2): before 1 July 1949: 70½; 1 July 1949 to 31 Dec 1950: 72; 1951-1958: 73; (v) "[Reserved]"; born on or after 1 Jan 1960: 75 (361-370, 1045) | OK. All rows match; (b)(2)(v) is "[Reserved]" and sits between the 1951-58 and 1960 rows, i.e. the 1959 gap. |
| (b)(3)-(4): 5% owner age-year only, not for governmental or church plans; uniform RBD plan option (372) | OK. |
| Edition string in §0 | OK. |

##### S23 26 CFR 1.401(a)(9)-5 (eCFR current, verbatim)
| Claim | Result |
|---|---|
| (a)(1): amount = balance ÷ applicable denominator; never exceeds the balance (376) | OK. |
| (a)(2): distribution calendar year (123) | OK. |
| (a)(3): first-year RMD by 1 April of the next year; others by 31 December (401) | OK. |
| (a)(5)(ii)-(iii): annuity purchase, year of purchase and later years (398) | OK. |
| (a)(6): excess distribution gives no credit later (396) | OK. |
| (b)(1): balance at the last valuation date of the preceding year, aggregating all accounts under the plan (376, 394) | OK; the spec says "31 December", which is exact for IRAs (S25 (b)(2)) and the usual case for plans (reg says "last valuation date ... adjusted"). |
| (b)(3): designated Roth account excluded from the balance through the year of death (373) | OK. |
| (c)(1): Uniform Lifetime Table, age "as of the employee's birthday in the relevant distribution calendar year"; RMD due for the year of death (135, 377, 395, 429) | OK. Quote matches. |
| (c)(2): Joint and Last Survivor Table when the sole beneficiary is a spouse more than 10 years younger (377, 1159) | OK. |

##### S24 26 CFR 1.401(a)(9)-9(c) (eCFR current, verbatim)
| Claim | Result |
|---|---|
| Table 2 to paragraph (c), ages 72 to 120+ (378-392) | OK, 49 of 49 entries equal (27.4 at 72 down to 2.0 at 120+). Checked by script against the eCFR text. |
| Applies to distribution calendar years from 1 January 2022 (393) | OK. The text is in paragraph (f)(1), "apply for distribution calendar years beginning on or after January 1, 2022". The spec says "applicability paragraph"; "(f)(1)" would be more exact (optional). |
| Table also used when the spouse is sole beneficiary but not more than 10 years younger (377) | OK. Paragraph (c) intro says so. |

##### S25 26 CFR 1.408-8 (eCFR current, verbatim)
| Claim | Result |
|---|---|
| (a)(4): SEP and SIMPLE IRAs are IRAs for §401(a)(9) (306) | OK. |
| (b)(1)(i): IRA RBD 1 April after the age year (372) | OK. |
| (b)(1)(ii): no lifetime RMD for a Roth IRA; spouse sole beneficiary may delay until the owner would have reached the applicable age (373, 424) | OK. |
| (b)(2): balance at 31 December of the preceding year (376) | OK. |
| (c)(1)-(2): spouse election, redesignation, deemed election on a contribution or a missed beneficiary RMD (423) | OK. |
| (c)(3): spouse is owner for all purposes including §72(t); election in the death year means taking the deceased's remaining RMD (423, 429) | OK. |
| (e)(1)(i), (e)(2)(i): per-IRA RMD, total from any one or more IRAs the person owns; (e)(3): no mixing with 403(b) or Roth (394) | OK. |

#### Counts

Claims checked: 105 (grouped as in the tables). OK 103 (including 3 with a note); MISMATCH 1 (M1); UNCLEAR 3 (U1 to U3); NOT FETCHED 0.

#### MISMATCH details

**M1. us.md line 132 (§1.2 table, row "59½").** The row lumps "457(b) access" with the 59½ rows and says only "attains age 59½. No source read says how the half year is counted". S18 §457(d)(1)(A)(i) does say how it is counted for a governmental 457(b): "the calendar year in which the participant attains age ... 59½". §4.3 (line 329) states this correctly, so the two sections disagree.
- Old: `| 59½ (10% additional tax; Roth qualified distribution; 457(b) access) | "attains age 59½". No source read says how the half year is counted from a date of birth | [S12 §72(t)(2)(A)(i); S17 §408A(d)(2)(A)(i); S18 §457(d)(1)(A)(i)] |`
- New: `| 59½ (10% additional tax; Roth qualified distribution) | "attains age 59½". No source read says how the half year is counted from a date of birth | [S12 §72(t)(2)(A)(i); S17 §408A(d)(2)(A)(i)] |` plus a new row `| 59½ for a governmental 457(b) (the plan may pay) | "the calendar year in which the participant attains age ... 59½" (calendar year) | [S18 §457(d)(1)(A)(i)] |`.
- The "Model at 1.0" paragraph below the table (line 139) says "Only 59½ and the Rule of 55's age ... bear on a month"; the lead may want a clause that the 457(b) test is by calendar year too. Same for the `us.age_59_half` hook (line 1038), which says `access` on every retirement account.

#### UNCLEAR (for the lead)

**U1.** us.md line 327 cites S12 §72(t)(10) (qualified public safety employees; "age 50 or 25 years of service, whichever is earlier"). §0 lists S12 as (t)(1), (2)(A), (3)(A), (6), (9) only, and the spec calls this "the age-50 rule". The text exists and is as described, but the section list for S12 in §0 does not cover it. Question: add "(10)" to S12's §0 entry and say "age 50 or 25 years of service" at line 327, or leave as is?

**U2.** us.md line 331 (and 1163) list the 401(k)(2)(B)(i) distribution events as severance, death, disability, hardship, 59½ in profit-sharing or stock bonus plans. The statute also lists events under paragraph (10) (plan termination) and others. Question: accept the spec's list as intentionally the in-scope subset, or add "(among others)"? It is not a numerical error and does not change the model.

**U3.** us.md line 427 says the survivor's basis in a taxable account is the FMV at death, citing §1014(a)(1). §1014(a) gives that basis to property acquired from a decedent, which for jointly held assets is the decedent's share only (§1014(b)(9), outside my sources; the spec itself raises the joint case at line 732 and §9 Q25). Question: should line 427 say "for the deceased's share of the account"?

#### † verdicts (items whose citations fall in S12 to S25)

- §1.2 Ages the rules turn on † : OK after fix (M1). All the S12, S17, S22, S23 cells are right; S18 cell is inexact.
- §4.3 Access: 59½, the 10% additional tax, the Rule of 55, 457(b) † : OK (U1 and U2 are notes only).
- §4.4 Roth withdrawals before 59½ † : OK.
- §5.1 Who must take them, and from when † (including "Born in 1959 †" and §9 Q1 †): OK. The statute text quoted at line 371 is verbatim, the reg paragraph (b)(2)(v) is "[Reserved]", and the birth-year arithmetic is right.
- §5.2 How much † : OK. All 49 Uniform Lifetime Table entries match S24.
- §5.3 First-year timing † : OK (S23 (a)(3), (b)(1)).
- §5.4 Roth conversions † : OK (S15, S16, S17 claims all match).
- §6 On death: what a surviving spouse inherits † : OK, with note U3 on line 427.

Spot-check of items outside the † headings citing these sources (lines 170, 303-310, 568, 1037-1045, 1101-1108, 1144-1171): all OK, except the line-132/1038 457(b) calendar-year point in M1.

### Citation check record: S26 to S33 (issue #70, docs/rules/us.md in worktree 70-us-citation-check)

#### Method
Read-only. On 2026-12-03 I downloaded each of the eight IRS PDFs directly from the URL given in the §0 table (https://www.irs.gov/pub/irs-pdf/<name>.pdf, HTTP 200, no alternative copy needed) with curl into the scratchpad and converted them with pdftotext (both -layout and raw modes). Every source was therefore read VERBATIM from the full text, not through a summariser. I located each claim's section in the PDF text and compared wording and numbers one by one (worksheet lines 1-25 of the QDCG worksheet, Schedule 1-A lines 37-43, the Tax Table example row, NIIT thresholds, RBD and 25%/10% text). Editions confirmed on the documents: Pub 501 (2025) dated Feb 4, 2026; Pub 554 (2025); Instr. 1040 (2025) dated Feb 25, 2026; Sch 1-A 2026 (Cat. 95872Q, created 6/16/26); Instr. 8960 (2025); Pub 575 (2025); Pub 590-B (2025); Pub 969 (2025). Statutes cited alongside (S5-S25 etc.) were not my task and were not checked here. No file in the repo was edited.

#### Table per source

##### S26 Pub 501 (2025)
| Source | Fetched / copy / mode | Claims checked (us.md line) and result |
|---|---|---|
| S26 | irs.gov/pub/irs-pdf/p501.pdf; verbatim | L130 "born before January 2, 1961" for 2025, 65 on day before 65th birthday ("Higher Standard Deduction for Age", "Spouse 65 or Older or Blind"): OK. L131 spouse who died counts as 65 only if 65 at time of death ("Death of spouse"; example Feb 14 1960 / Feb 13 2025): OK. L149 married for whole year of death ("Spouse died during the year"): OK. L150 joint return for year of death unless survivor remarries before year end (and deceased spouse then files MFS): OK. L151 year of death is last year to file jointly with deceased ("Qualifying Surviving Spouse": "The year of death is the last year for which you can file jointly"): OK. L152 decedent's standard deduction same as if alive, age addition only if 65 at death ("Decedent's final return", "Death of spouse"): OK. L155 QSS uses joint rates and joint (highest) standard deduction ("This filing status entitles you to use joint return tax rates and the highest standard deduction"): OK. L155 two years after year of death: OK. L155 conditions (a) entitled to file joint return for year of death, (b) not remarried, (c) home with child, paid over half cost ("Eligibility rules" tests 1-5): OK, see note N1. |

##### S27 Pub 554 (2025)
| S27 | irs.gov/pub/irs-pdf/p554.pdf; verbatim | L130 age-65 treatment ("65th birthday is on or before January 1 of the following year"; "born before January 2, 1961"): OK. L258 senior deduction available whether or not itemising (Tip: "can claim ... whether they claim the standard deduction or itemize"; printed p. 24-25): OK. L258 it adds to the age-65 addition ("in addition to the higher standard deduction ... for age"): OK. Also consistent: $6,000/$12,000, $75,000/$150,000 MAGI. |

##### S28 Instructions for Form 1040 (2025), dated Feb 25, 2026
| S28 | irs.gov/pub/irs-pdf/i1040gi.pdf; verbatim | L208 Tax Table for taxable income under $100,000, Tax Computation Worksheet at $100,000 or more (line 16 text; QDCG worksheet lines 22 and 24): OK. L208 example: joint, $25,300-$25,350, $2,562 for 2025, printed p. 68 (single column shows $2,801; MFJ column $2,562): OK. L208 "one amount for each $50 band": see MISMATCH M1 (minor). L235-L250 QDCG worksheet p. 38, mapping of spec steps to lines: line 4 = QD+G (spec step 1: OK); line 5 = max(0,TI-P) (step 2: OK); line 10 = min(TI, line 4) (step 3: OK); lines 6-9 (Z, min(TI,Z), min(O, that), difference taxed 0%) (step 4: OK); lines 11-17 (line 12 = A - z; line 14 = min(TI,F); line 15 = O + z; line 16 = max(0, 14-15); line 17 = min(12,16); line 18 = 15%) (step 5: OK); lines 19-21 (t = A - z - f, 20%) (step 6: OK); lines 22-25 (tax on O, sum, tax on TI, smaller of 23 and 24) (step 7: OK). "No 28%-rate or section 1250 gain" claim: the worksheet is the one used when Schedule D Tax Worksheet is not required: OK. Worksheet floors lines 5 and 16 at zero (L284): OK. L152 and L261 Sch 1-A Part V instructions: "Death of a taxpayer in 2025 ... died in 2025 before reaching age 65 ... doesn't qualify"; example Feb 14 1960 / Feb 13 2025 qualifies, Feb 12 does not: OK. (Instructions for Schedule 1-A start at printed p. 101 of this PDF; Part V text on p. 110.) |

##### S29 Schedule 1-A (Form 1040) 2026
| S29 | irs.gov/pub/irs-pdf/f1040s1a.pdf; verbatim | L130, L260 lines 42a-42b "born before January 2, 1962": OK. L255 Part V lines 37-43: line 38 $75,000 ($150,000 MFJ), line 39 excess, line 40 x 6%, line 41 $6,000 less that, 42a/42b enter the same line 41 amount for each qualified person, 43 sum: OK, so a two-qualifier joint return falls by 12% of the excess: OK; gone at $175,000 / $250,000: arithmetic checked (75,000 + 6,000/0.06 = 175,000; 150,000 + 100,000 = 250,000): OK. L256 Part I: line 3 = line 1 (Form 1040 line 11b, AGI) + line 2e (Puerto Rico exclusion, Form 2555 lines 45 and 50, Form 4563 line 15): OK, so MAGI = AGI when none apply. Spec says "foreign exclusions"; Puerto Rico and American Samoa income are included in 2e, fine (see N2). |

##### S30 Instructions for Form 8960 (2025)
| S30 | irs.gov/pub/irs-pdf/i8960.pdf; verbatim | L267 thresholds: "Married filing jointly or Qualifying surviving spouse $250,000; Married filing separately $125,000; Single or Head of household $200,000": OK. 3.8% of the smaller of MAGI excess and NII: OK. "Not indexed" rests on S11, not S30 (S30 does not say). |

##### S31 Pub 575 (2025)
| S31 | irs.gov/pub/irs-pdf/p575.pdf; verbatim | L302, L315 "Fully Taxable Payments": "Amounts withheld from your pay on a tax-deferred basis aren't considered part of the cost": OK. L303 designated Roth account qualified distribution = after 5-tax-year period AND (59 1/2, death/beneficiary, or disability): OK; non-qualified: "designated Roth account is treated as a separate contract": OK. L353 non-qualified Roth 401(k) "the rules discussed in this section apply": OK (spec's "general rules of its pension chapter" is a fair paraphrase; the section is Taxation of Periodic Payments). L133, L326 Rule of 55: "separated from service in or after the year in which you reach age 55"; example George separated at 49, distribution in the year he reached 55, does not qualify: OK, verbatim wording matches. L327, L326 public safety age 50 (earlier of age 50 or 25 years of service): OK. L372 required beginning date: April 1 of year after the later of year reaching the age and year of retirement from the employer maintaining the plan; 5% owner uses age year, not for governmental or church plans; plan may require age-year start for everyone ("your plan may require you ... even if you haven't retired"): OK. L397 tax = 25% of the RMD shortfall, 10% if corrected in the correction window ("Tax on Excess Accumulation"): OK. |

##### S32 Pub 590-B (2025)
| S32 | irs.gov/pub/irs-pdf/p590b.pdf; verbatim | L305 "Ordinary income. Distributions from traditional IRAs that you include in income are taxed as ordinary income": OK. L305 "Fully taxable": no basis means any distributions fully taxable: OK. L423 "Inherited from spouse": options (1 designate self as owner, 2 roll into own IRA or to extent taxable into qualified plan/403(b)/457, 3 treat yourself as beneficiary); deemed election if contributions made or beneficiary RMD missed; applies only if sole beneficiary with unlimited right to withdraw: OK (option 3 cited as "S32 option 3": OK). L425 rolling over to the spouse's own IRA among the choices: OK. |

##### S33 Pub 969 (2025)
| S33 | irs.gov/pub/irs-pdf/p969.pdf; verbatim | L309 HSA 20% additional tax; "no additional tax on distributions made after the date you are disabled, reach age 65, or die": OK (spec's "Medicare age" gloss follows statute S19; S33 itself says age 65, which the spec also quotes). L426 "If your spouse is the designated beneficiary of your HSA, it will be treated as your spouse's HSA after your death": OK. |

#### Counts
OK: 37 claim-items (every claim listed above except M1), MISMATCH: 1 (minor), UNCLEAR: 0 (two notes N1, N2 for the lead, not blocking), NOT FETCHED: 0.

#### MISMATCH details
M1 (minor, us.md line 208, S28 p. 68 / Tax Table). Spec says: "The Table gives one amount for each $50 band (for example joint taxable income of $25,300 to $25,350 gives $2,562 for 2025 [S28 p. 68])". Source: the 2025 Tax Table has $50 bands only from $3,000 of taxable income; below that the bands are narrower (for example $25 bands such as 1,025-1,050 and smaller bands near zero). The example and figure are correct. Minimal fix:
- Old: "The Table gives one amount for each $50 band (for example"
- New: "From $3,000 of taxable income up, the Table gives one amount for each $50 band (for example"
Optional; no effect on the model since the rate schedule is used.

#### UNCLEAR / notes for the lead (not decided)
N1 (L155, S26 "Eligibility rules"): the spec says the home is "of a dependent son, stepson, daughter or stepdaughter" (statute S6). Pub 501 test 3 says a child or stepchild "whom you can claim as a dependent or could claim as a dependent except that" the child had gross income of $5,200 or more, filed a joint return, or you could be claimed as a dependent; foster children excluded. Question: is the plain word "dependent" in the spec acceptable, or should the "could claim except" nuance be stated? It does not change the conclusion that the pack cannot test the condition.
N2 (L256): spec says MAGI is "AGI plus foreign exclusions". Sch 1-A line 2e covers Puerto Rico excluded income, Form 2555 foreign earned income and housing exclusions, and Form 4563 (American Samoa). "Foreign exclusions" is a loose but harmless summary; the lead may wish to say "excluded foreign and territory income".

#### † verdicts (items whose citations fall wholly or partly in S26-S33)
- §1.2 Ages the rules turn on: S26, S27, S29, S31 parts OK (65, 65-at-death, 1961/1962 dates, Rule of 55 wording). Verdict: OK (rows citing S7, S8, S12, S17, S18, S22, S23 not in my scope).
- §2 Filing status: S26 claims all OK, S28 Part V example OK. Verdict: OK (S6, S9, S10 not in my scope).
- §3.3 Indexing, rounding, Tax Table: S28 claims OK except minor M1. Verdict: OK after fix (M1 optional wording).
- §3.5 QDCG stacking: S28 p. 38 worksheet mapping checked line by line, all steps and line references correct. Verdict: OK (Z and F figures cite S1/S2, not mine; note the 2025 worksheet figures $96,700 / $600,050 are 2025 and the spec uses 2026/2027 figures from S1/S2, as intended).
- §3.6 Senior deduction: S27, S28, S29 claims OK. Verdict: OK (S8 and S7 parts not in my scope).
- §3.7 NIIT: S30 thresholds OK. Verdict: OK (S11 not in scope).
- §4.3 Access (Rule of 55 and public-safety text): S31 OK. Verdict: OK (S12, S13, S18 not in scope).
- §4.4 Roth withdrawals before 59 1/2: S31 OK. Verdict: OK (S15 not in scope).
- §5.1 RBD (L372) and §5.2 missed-RMD tax (L397): S31 OK. Verdict: OK (S13, S14, S22, S25 not in scope).
- §6 On death: S26 (QSS etc.), S32, S33 OK. Verdict: OK (S6, S9, S10, S14, S19, S20, S25 not in scope).

### Citation check record: S34 to S46 (issue #70, docs/rules/us.md)

Checked 2026-12-03 against the worktree copy of us.md. us.md line numbers below are from that copy.

#### Method

I read us.md Conventions (lines 1-20), the §0 table and every line that cites S34-S46 (mainly §11, plus §18, §19 and §9 Q20-Q22). I then fetched each source myself on 2026-12-03.

- **S34-S37 (IRS PDFs)** were downloaded straight from irs.gov (`/pub/irs-drop/...`) and converted with `pdftotext -layout`. I read the whole text of each. Verbatim, no summariser.
- **S38** was downloaded as HTML from irs.gov and I read the relevant paragraph as source text. Verbatim. A WebFetch summary was also run first, but the quotes below are from the raw page.
- **S39-S46 (statutes)** were downloaded as HTML from law.cornell.edu (the LII copy the spec also uses). I stripped the tags and read the subsection text directly. Verbatim. The uscode.house.gov copy was not tried, because the LII copy came through. The spec's Q15 asks the checker to compare LII with uscode.house.gov; I did not do that. The statute text read was LII's, as the spec's.
- For two statute pages (§402 and §414) a WebFetch summariser was tried first. It truncated quotes, so I did not rely on it. Everything reported comes from the raw text.
- No secondary or commercial sites were used. Nothing from memory.
- Figures were compared number by number. Where a claim cites a subsection outside the spec's stated read range (for example §219(g)(5), §219(c), §223(b)(4), (5), (8)), I read it anyway and say so.

Scratch copies of the downloads are in `C:/Users/carey/AppData/Local/Temp/claude/cbbeec08fe77c767/2393498b-70ef-4315-9006-86aa72692662/scratchpad/dl/`.

#### Source tables

##### S34: Notice 2025-67 (2026 amounts)
Fetched https://www.irs.gov/pub/irs-drop/n-25-67.pdf, 6 pages, read verbatim in full.

| Claims checked (us.md line) | Result |
|---|---|
| 402(g)(1) $24,500 (459); 457(e)(15) $24,500 (460) | OK ("increased from $23,500 to $24,500", both) |
| Catch-up 50+ $8,000 (461); 60-63 $11,250 (462) | OK ("remains $11,250"; "attain age 60, 61, 62, or 63 in 2026") |
| Roth catch-up threshold $150,000, 2025 wages (463, 474); prior $145,000 (474) | OK ("The Roth catch-up wage threshold for 2025 ... is increased from $145,000 to $150,000") |
| Quote "(other than a plan described in section 408(k) or (p))" (475) | OK, verbatim |
| Quote "who attain age 60, 61, 62, or 63 in 2026" (468) | OK, verbatim |
| 401(a)(17) $360,000 (464, 499) | OK |
| 415(c)(1)(A) $72,000 (489) | OK |
| SIMPLE: $17,000 (537); $18,100 (538); catch-up $4,000 (539); 60-63 $5,250 (540); certain plans $3,850 (541) | OK, all five |
| SIMPLE additional nonelective $5,300 (505) | OK (408(p)(2)(A)(iv), $5,100 to $5,300) |
| IRA $7,500, catch-up $1,100 (511, 512) | OK |
| IRA deduction ranges: single $81,000-$91,000; joint $129,000-$149,000; spouse-of-participant $242,000-$252,000 (513-515) | OK |
| Roth IRA ranges: single $153,000-$168,000; joint $242,000-$252,000 (516, 517) | OK |
| Widths $10,000 / $20,000 / $10,000 (524) | OK (arithmetic from the published ranges) |
| 544: "The notices give no separate figure" for higher-limit SIMPLE aged 60-63 | OK (neither S34 nor S35 gives one; see Q20 note under S40) |

##### S35: Notice 2026-66 (2027 amounts)
Fetched https://www.irs.gov/pub/irs-drop/n-26-66.pdf, 6 pages, read verbatim in full.

| Claims checked | Result |
|---|---|
| 402(g)(1) and 457(e)(15) $25,500 (459, 460) | OK |
| Catch-up $8,500; 60-63 $11,750 (461, 462) | OK |
| Roth threshold $155,000, applied to 2026 wages (463, 474) | OK |
| 401(a)(17) $375,000 (464, 499) | OK |
| 415(c)(1)(A) $75,000 (489) | OK |
| SIMPLE $17,500; $19,100; catch-ups $4,000 / $5,250 / $3,850 (537-541) | OK. The notice says the $19,100 figure is for "employee elective deferrals for SIMPLE retirement accounts maintained by certain eligible employers" |
| IRA $7,500 and $1,100 (511, 512) | OK ("remains") |
| IRA deduction ranges: $83,000-$93,000; $133,000-$153,000; $250,000-$260,000 (513-515) | OK |
| Roth IRA ranges: $158,000-$173,000; $250,000-$260,000 (516, 517) | OK |

##### S36: Rev. Proc. 2025-19 (2026 HSA)
Fetched https://www.irs.gov/pub/irs-drop/rp-25-19.pdf, read verbatim in full. §2.01 is the section cited.

| Claims | Result |
|---|---|
| Self-only $4,400; family $8,750 (552, 553) | OK (§2.01(1)) |
| HDHP minimum deductible $1,700 / $3,400; out-of-pocket max $8,500 / $17,000 (555, 556) | OK (§2.01(2)) |

##### S37: Rev. Proc. 2026-24 (2027 HSA)
Fetched https://www.irs.gov/pub/irs-drop/rp-26-24.pdf, read verbatim in full. Section is §3.01 (the spec cites no section, only "S37"; fine).

| Claims | Result |
|---|---|
| Self-only $4,500; family $9,000 (552, 553) | OK (§3.01(1)) |
| Minimum deductible $1,750 / $3,500; out-of-pocket max $8,700 / $17,400 (555, 556) | OK (§3.01(3)) |

##### S38: IR-2025-91 (Sept. 15, 2025)
Fetched https://www.irs.gov/newsroom/treasury-irs-issue-final-regulations-on-new-roth-catch-up-rule-other-secure-2point0-act-provisions as raw HTML, read verbatim.

Source text: "The provisions in the final regulations relating to the Roth catch-up requirement generally apply to contributions in taxable years beginning after Dec. 31, 2026. However, the final regulations provide a later applicability date for certain governmental plans and plans maintained under a collective bargaining agreement. The final regulations also permit plans to implement the Roth catch-up requirement for taxable years beginning before 2027 using a reasonable, good faith interpretation of statutory provisions. The final regulations do not extend or modify the administrative transition period provided under Notice 2023-62, which generally ends on Dec. 31, 2025."

| Claims (line 476, 1059) | Result |
|---|---|
| Release date 15 September 2025 | OK |
| Quote "generally apply to contributions in taxable years beginning after Dec. 31, 2026" | OK, verbatim |
| Some governmental and collectively bargained plans have later dates | OK |
| Quote: plans "may implement the requirements using a reasonable, good faith interpretation of statutory provisions" | MISMATCH (M1): the quoted words are not in the source in that order; "may implement the requirements" is not source text |
| "The administrative transition period ended 31 December 2025" | MISMATCH (M1, same item): the source says it "generally ends on Dec. 31, 2025" |

##### S39: 26 U.S.C. §402
LII https://www.law.cornell.edu/uscode/text/26/402, raw text read, verbatim.

| Claims | Result |
|---|---|
| 466 quote "the elective deferrals of any individual for any taxable year" | OK, verbatim in §402(g)(1)(A) |
| 466/545 §402(g)(3)(D) lists SIMPLE deferrals as elective deferrals | OK: "(D) any elective employer contribution under section 408(p)(2)(A)(i)" |
| 466 "Pre-tax and designated Roth deferrals share it" | OK, but indirect. §402(g)(1)(A) last sentence refers to "the designated Roth contributions of the individual", and §402A(c)(1) (read on LII, not a listed S39 range) defines a designated Roth contribution as an elective deferral. Cite is fine as written. |
| 491 SEP cap "same dollar amount" §402(h)(2)(B) | OK: "(B) the limitation in effect under section 415(c)(1)(A), reduced in the case of any highly compensated employee ... by the amount taken into account ... under section 408(k)(3)(D)" |
| 500 SEP contributions "not treated as distributed or as the employee's own contributions" within (h)(2) limit | OK: (h)(1)(A) "shall not be treated as distributed or made available to the employee or as contributions made by the employee" |
| 502 SEP: lesser of 25% of compensation from that employer and the 415(c) amount | OK: (h)(2)(A) "25 percent of the compensation (within the meaning of section 414(s)) from such employer includible in the employee's gross income for the year (determined without regard to the employer contributions to the simplified employee pension)" |
| 568 "read with §402(e)(3) and (h)(1)(B)" | OK: (g)(1)(A) opens "Notwithstanding subsections (e)(3) and (h)(1)(B)" |

##### S40: 26 U.S.C. §414(v)
LII https://www.law.cornell.edu/uscode/text/26/414, raw text read, verbatim.

| Claims | Result |
|---|---|
| 461, 462, 1039: (v)(2)(B)(i) and (E)(i); 60-63 test | OK. (B)(i): "(the adjusted dollar amount, in the case of an eligible participant who would attain age 60 but would not attain age 64 before the close of the taxable year)"; (E)(i) "greater of $10,000 or 150 percent of the 2024 amount" |
| 468 quote "who would attain age 50 by the end of the taxable year" | OK, verbatim (v)(5)(A). See U3 about (v)(5)(B) |
| 469 lesser of dollar amount and compensation less other elective deferrals | OK: (v)(2)(A)(i), (ii) |
| 470, 490 catch-ups outside 415(c) | OK: (v)(3)(A)(i) exempts them from "401(a)(30), 402(h), 403(b), 408, 415(c), and 457(b)(2)" |
| 471 no 414(v) catch-up where 457(b)(3) higher limit applies | OK: (v)(6)(C) "This subsection shall not apply to a participant for any year for which a higher limitation applies to the participant under section 457(b)(3)." |
| 474 preceding-year wages from the sponsoring employer exceed threshold, then Roth only; threshold was $145,000, indexed, rounds down to multiple of $5,000 | OK: (v)(7)(A) "whose wages (as defined in section 3121(a)) for the preceding calendar year from the employer sponsoring the plan exceed $145,000 ... designated Roth contributions"; (v)(7)(E) "rounded to the next lower multiple of $5,000" |
| 475 "does not cover SEPs or SIMPLE IRAs" [(v)(7)(C)] | OK: (7)(C) excludes plans in (6)(A)(iv), "an arrangement meeting the requirements of section 408(k) or (p)" |
| 475 "covers 401(k), 403(b) and governmental 457(b)" cited to (v)(6)(A)(iii) | MISMATCH (M2, pin cite only): (iii) is only the 457 plan of an employer in 457(e)(1)(A). 401(k) and 403(b) are (i) and (ii) |
| 477 no wages from that employer, no rule | OK on the text (test reads "wages ... from the employer sponsoring the plan") |
| 539-541 SIMPLE catch-ups cites (B)(ii), (E)(ii), (B)(iii) | OK. (B)(iii) applies to plans of an eligible employer under 408(p)(2)(E)(i)(I) or (II): "110 percent of the dollar amount in effect under clause (ii) for calendar year 2024". |
| 544 / Q20 "$3,850 applies at every age 50 or over in those plans" (proposal) | Consistent with the text: (E) supplies an adjusted amount only for clauses (B)(i) and (B)(ii), not for (B)(iii). The statute has no 60-63 step for (iii) plans. Reported for the lead; not decided here. |
| 1036, 1039 | OK |

##### S41: 26 U.S.C. §415(c)
LII https://www.law.cornell.edu/uscode/text/26/415, raw text read, verbatim.

| Claims | Result |
|---|---|
| 489 limit is lesser of dollar amount and 100% of participant's compensation | OK: "(A) $40,000 [indexed], or (B) 100 percent of the participant's compensation" |
| 490 what counts: employee deferrals and employer contributions | OK: (c)(2) "annual addition" is "(A) employer contributions, (B) the employee contributions, and (C) forfeitures" |
| 489 wording "with one employer" | See U2: not in §415(c)(1) text |

##### S42: 26 U.S.C. §219
LII https://www.law.cornell.edu/uscode/text/26/219, raw text read, verbatim.

| Claims | Result |
|---|---|
| 512, 1036 catch-up at 50: (b)(5)(B) "has attained the age of 50 before the close of the taxable year" | OK |
| 519 cap at compensation: (b)(1)(B) "compensation includible in the individual's gross income" | OK |
| 519 spousal rule (c), "couple's combined Earnings less the other spouse's IRA contributions" | OK. The whole of §219(c) is now read. (c)(1)(B): own compensation plus spouse's compensation, reduced by spouse's deduction, nondeductible contribution and Roth IRA contribution. Applies only if a joint return is filed and the person's compensation is less than the spouse's ((c)(2)). See note N1. |
| 520 reduction = limit x (AGI - bound) / $10,000 ($20,000 joint) | OK: (g)(2)(A) |
| 521 $200 floor | OK: (g)(2)(B) |
| 522 round down to multiple of $10 | OK: (g)(2)(C) |
| 523 AGI after §86, without regard to the IRA deduction | OK: (g)(3)(A)(i)-(ii) |
| 524 spouse-of-participant range $10,000 | OK: (g)(7)(B) "the amount applicable under paragraph (2)(A)(ii) shall be $10,000" |
| 530 default "active participant" | See N2 (the (g)(5) definition is now read) |
| 570 deduction under (b)(1) | OK |

##### S43: 26 U.S.C. §408A(c)(3)
LII https://www.law.cornell.edu/uscode/text/26/408A, raw text read, verbatim.

| Claims | Result |
|---|---|
| 525 reduction over $15,000 ($10,000 joint) | OK: (c)(3)(A)(ii). Note N3: the text says "joint return or a married individual filing a separate return" |
| 525 same $200 floor and $10 rounding | OK: "The rules of subparagraphs (B) and (C) of section 219(g)(2) shall apply" |
| 525 AGI leaves out Roth conversion income | OK: (c)(3)(B)(i) "except that any amount included in gross income under subsection (d)(3) shall not be taken into account" |

##### S44: 26 U.S.C. §223(b)
LII https://www.law.cornell.edu/uscode/text/26/223, raw text read, verbatim.

| Claims | Result |
|---|---|
| 554, 1037, 1068 +$1,000 aged 55+, not indexed | OK: (b)(3)(A) "attained age 55 before the close of the taxable year"; (b)(3)(B) table "2009 and thereafter $1,000" |
| 558 yearly limit is the sum of monthly limits; 1/12 each eligible month | OK: (b)(1), (b)(2) ("1/12 of" the annual amount for coverage "as of the first day of such month"). See U1 on (b)(8). |
| 559, 1042 zero from first month entitled to Medicare | OK, verbatim sense: "(7) The limitation ... for any month ... shall be zero for the first month such individual is entitled to benefits under title XVIII of the Social Security Act and for each month thereafter." |
| 562 Q22: how spouses divide family limit | Text now read: (b)(5): if either spouse has family coverage, both are treated as having family coverage; the limit "(after the application of subparagraph (A) and without regard to any additional contribution amount under paragraph (3))" is reduced by Archer MSA payments, then "divided equally between them unless they agree on a different division". The proposal (one family limit per household plus each spouse's own $1,000) matches this text. |
| 563 Q22: employer HSA contributions count against the limit | Text now read: (b)(4)(B) reduces the limit by "the aggregate amount contributed to health savings accounts of such individual which is excludable from the taxpayer's gross income ... under section 106(d)". So the usual reading is supported. |
| 571 deduction under (b)(1) | OK |

##### S45: 26 U.S.C. §457(b), (c)
LII https://www.law.cornell.edu/uscode/text/26/457, raw text read, verbatim.

| Claims | Result |
|---|---|
| 460 governmental 457(b) limit is the (b)(2) amount | OK: (c) "shall not exceed the amount in effect under subsection (b)(2)(A) (as modified by any adjustment provided under subsection (b)(3))" |
| 467 457(b) separate from 402(g); nothing counts 401(k)/403(b) against it | OK. (c) refers only to what is "deferred under subsection (a)" (457). §402(g)(3)(A)-(D) lists 401(k) CODA, 408(k)(6) SEP, 403(b) and SIMPLE deferrals and does not list 457(b). No coordination rule appears in either text. |
| 471 last 3 years before normal retirement age | OK: (b)(3) "for 1 or more of the participant's last 3 taxable years ending before he attains normal retirement age under the plan" |
| 495 / Q20 457(b) and 415(c) | §457(b)(2)-(c) contain no reference to §415. In the §415 page I searched for "section 457": the only hit is an amendment history note. §415(k) was not read. Not decided. |

##### S46: 26 U.S.C. §408(p)(2)
LII https://www.law.cornell.edu/uscode/text/26/408, raw text read, verbatim.

| Claims | Result |
|---|---|
| 504 match up to the "applicable percentage", 3%; or 2% non-elective | MISMATCH (M3): base figures right but incomplete; see M3 |
| 538 "higher limit" plans (E)(i)(I) or (II) | OK: (E)(i)(I)-(II) "adjusted dollar amount" = 110% of the 2024 $10,000 figure, for eligible employers (no other plan in the prior 3 years, (E)(iv)) with <= 25 employees, or that elect |

#### Counts

By individual claim, roughly (a claim that cites several figures at once counted as one per figure group): OK about 107; MISMATCH 3 (M1, M2, M3); UNCLEAR 3 (U1-U3); NOT FETCHED 0.

All 13 sources were fetched and read verbatim (S34-S38 from irs.gov; S39-S46 from the LII copy). The uscode.house.gov copy was not read.

#### MISMATCH details

**M1. us.md line 476 (S38).** Two wording items in one bullet.
- Old: `For 2026, plans "may implement the requirements using a reasonable, good faith interpretation of statutory provisions". The administrative transition period ended 31 December 2025 [S38].`
- New: `For 2026, the final regulations "permit plans to implement the Roth catch-up requirement for taxable years beginning before 2027 using a reasonable, good faith interpretation of statutory provisions". They "do not extend or modify the administrative transition period provided under Notice 2023-62, which generally ends on Dec. 31, 2025" [S38].`
- Both are wording fidelity. The substance (2026 runs on good faith; regulations apply from 2027) is correct.

**M2. us.md line 475 (S40 pin cite).**
- Old: `The rule covers 401(k), 403(b) and governmental 457(b) plans [S40 §414(v)(6)(A)(iii)].`
- New: `The rule covers 401(k), 403(b) and governmental 457(b) plans [S40 §414(v)(6)(A)(i)-(iii), read with (v)(7)(C)].`
- (iii) is only the 457 plan. 401(k) falls under (i) and 403(b) under (ii). The rule reaches all of (i)-(iii) because (7)(C) excludes only (iv).

**M3. us.md line 504 (S46).** Omits the statutory election and the lower-percentage rule.
- Old: `The employer either matches up to the "applicable percentage", **3%**, or makes a 2% non-elective contribution [S46 §408(p)(2)]. ... The pack raises `us.simple_employer_above_statute` if the rule exceeds 3% matched, or 2% fixed.`
- New: `The employer either matches up to the "applicable percentage", **3%**, or makes a 2% non-elective contribution [S46 §408(p)(2)(A)(iii), (B)(i), (C)(ii)(I)]. An employer may elect a lower matching percentage, not below 1% (§408(p)(2)(C)(ii)(II)). A larger employer that makes the §408(p)(2)(E)(i)(II) election uses 4% for the match and 3% for the non-elective contribution (§408(p)(2)(B)(iii), (C)(ii)(IV)). The non-elective contribution counts compensation only up to the §401(a)(17) limit and only for employees with at least $5,000 pay. The pack raises `us.simple_employer_above_statute` if the rule exceeds the matching or fixed percentage for the plan's kind.`
- The last sentence changes a design point (what the warning compares against). The lead should decide that; the cited text is as above. Also note: (A)(iv) lets an employer make a different non-elective contribution of up to 10% of compensation (capped at the §408(p)(2)(A)(iv) dollar amount, $5,300 for 2026), in place of the 3% match route. Line 505 already mentions the $5,300.

#### UNCLEAR items (questions for the lead)

- **U1 (us.md 558, 561; §223(b)(8)).** The spec says the limit is the sum of monthly limits and "the months of coverage follow the contribution's dates". §223(b)(8)(A) (read) says a person who is an eligible individual "during the last month of such taxable year" is treated as eligible, with the same plan, for every month of that year, subject to the testing period and 10% additional tax in (b)(8)(B). That is a rule that can raise the limit for someone who becomes covered mid-year. Should the spec mention it (or §10 list it as not modelled)? It is outside the S44 range the spec cites ((b)(1)-(3), (b)(7)).
- **U2 (us.md 489; S41).** The spec says annual additions "with one employer". The §415(c)(1) text read says additions "with respect to a participant" and "to the participant's account" and does not say "one employer". Any single-employer or aggregation rule would come from other subsections of §415 (not in S41's range, not read). Keep the wording, widen S41's range, or reword?
- **U3 (us.md 468; §414(v)(5)).** The spec quotes only (v)(5)(A) as the test for an eligible participant. (v)(5)(B) adds a second condition: a participant "with respect to whom no other elective deferrals may (without regard to this subsection) be made to the plan ... by reason of the application of any limitation or other restriction described in paragraph (3) or comparable limitation". Does the spec need to say that a catch-up is only for a person who has reached the ordinary limit (or a plan limit)? The model's "limit plus catch-up" cap in line 482 looks consistent, but the lead should confirm.

#### Notes for the lead (not counted above)

- N1. Line 519 asks the checker to confirm §219(c) against the full subsection. Done: the spec's reading is right. It could add "on a joint return, for the spouse with less compensation" (§219(c)(2)).
- N2. Line 530 says the full definition of "active participant" in §219(g)(5) was not read. Now read: it covers 401(a) trusts, 403(a), government plans, 403(b), SEP and SIMPLE, and says an eligible 457(b) plan "shall not be treated as a plan described in subparagraph (A)(iii)" (so 457(b) does not count). The spec's default is narrower (no defined-benefit or government-plan participation), but it is a person fact the user can set. Line 530 and line 519 status sentences ("was not read", "Only the opening ... was read") are now stale.
- N3. §408A(c)(3)(A) uses $10,000 for "a joint return or a married individual filing a separate return". Line 525 states $10,000 for joint only. Matters only if married-filing-separately is modelled.
- N4. §415(c)(1)(A) as printed on LII shows the unindexed $40,000. The spec uses the indexed figures from S34 and S35, which is correct.
- N5. Q20/Q22 asks: the 457(b)/402(g) separation (Q20) is confirmed by the text of §457(c), §402(g)(3). The HSA points in Q22 (spouse division, employer contributions) are supported by §223(b)(4)-(5) as quoted above; the Medicare month start is not in the text (§223(b)(7) says "first month such individual is entitled"; entitlement timing is Social Security Act, S59) and stays the spec's assumption.

#### † verdicts (items whose citations fall wholly or partly in S34-S46)

| † item | Verdict |
|---|---|
| §11.1 header and table (459-464) | OK (every figure matches S34 and S35) |
| One limit across all employers (466) | OK |
| 457(b) is separate (467) | OK: §457(c) and §402(g)(3) read; no coordination rule found |
| Who gets a catch-up (468) | OK, with U3 open |
| Roth catch-up rule from 2026 (473-477) | OK after fix (M1 line 476 wording; M2 line 475 pin cite) |
| §11.2 415(c) (488-495) | OK; U2 is a wording question on "one employer" |
| §11.4 IRAs table and rules (507-531) | OK. All S34/S35 numbers match; statute text for §219(g), (b), (c) and §408A(c)(3) matches. |
| Traditional IRA deduction (520-524) | OK |
| Roth IRA (525) | OK (N3 note) |
| §11.6 HSA table and Medicare rule (548-559) | OK on figures and §223(b)(7); U1 is an omission question about §223(b)(8) |
| §11.5 SIMPLE (not marked †) | OK on S34/S35 figures; M3 on line 504 |

### Citation Checker record: S47 to S59 (issue #70)

Checked 2026-12-03 against docs/rules/us.md in worktree RetireCraft-wt/70-us-citation-check (read only; no repo file changed).

#### Method

I read the Conventions and section 0, then grepped us.md for every `S47`..`S59` and read the surrounding text (sections 12 to 16, plus the milestone, scheduled-change and open-question lines). I fetched each source today with WebFetch. WebFetch passes every page through a small summariser model that is limited to quotes under 125 characters, so for each statute I asked for consecutive verbatim segments covering every clause. Those segments are quoted by the summariser; I could not diff them against the raw page, so "verbatim" below means "verbatim segments returned by the summariser, in statutory order, not a raw download". Where the summariser only paraphrased, I say so. LII (law.cornell.edu) was NOT refused today, so all US Code sources were read on the cited host. Two exceptions: Rev. Proc. 2025-25 was downloaded as a PDF and read with `pdftotext` (true verbatim, own reading), and 20 CFR 404.2 was read on govinfo.gov (CFR 2024 edition, revised as of 1 April 2024) because ecfr.gov redirects automated requests to unblock.federalregister.gov and I did not follow that. LII pages for 42 USC 402 (696k characters) and 415 (331k characters) are longer than one fetch window, so I read 402 in 100k-character windows (statute text for (e)(2), (k), (q) and (w) was found in windows 0, 100k and 200k) and 415 in window 0 (covers (i)(1)-(2)). No commercial or secondary site and no memory was used. Birth-year tables in 12.2 were re-derived by me from (l)(1)-(3) and the 404.2(c)(4) rule.

#### Per-source tables

##### S47: 26 USC 86 (LII, verbatim segments via summariser)
| Claim (us.md line) | Result |
|---|---|
| P = M + B/2; M = AGI without section 86 plus tax-exempt interest (667) [(b)(1),(b)(2)] | OK. Statute also lists sections 85(c), 135, 137, 221, 911, 931, 933 as disregarded; spec's "without any Social Security" is a simplification, not wrong. |
| Base amounts $25,000 / $32,000; adjusted $34,000 / $44,000 (671-672) [(c)(1)(A),(B); (c)(2)(A),(B)] | OK |
| Not indexed; fixed figures (667, 1069) | OK. No indexing text in section 86 (summariser statement; I read all of (a)-(d)). |
| b < P <= a: min(B/2, (P-b)/2) (675) [(a)(1)] | OK |
| P > a: min(0.85B, 0.85(P-a) + min(first tier, (a-b)/2)) (676), never more than 85% (677) [(a)(2)] | OK. "(such excess)" in (a)(2)(A)(i) is the excess over the adjusted base amount; (ii) is the lesser of the (a)(1) amount and half of (a minus b). |
| (a-b)/2 = $4,500 single, $6,000 joint (676) | OK (arithmetic) |
| Verifier example (679): 19,600 | OK, recomputed: P=60,000; tier1=min(20,000,14,000)=14,000; 0.85*16,000=13,600; +min(14,000,6,000)=19,600; cap 34,000. |
| MFS base amounts zero (680) [(c)(1)(C)] | MISMATCH (minor, see below) |
| Repayments (d)(2) (680) | OK (exists, (d)(2)(A)-(B)) |

##### S48: 26 USC 121 (LII, verbatim segments via summariser)
| Claim (line) | Result |
|---|---|
| 5-year period, owned and used as principal residence, aggregating 2 years (709) [(a)] | OK |
| $250,000 (709) [(b)(1)] | OK |
| $500,000 joint: either spouse owns; both use; neither barred by (b)(3) (710-713) [(b)(2)(A)] | OK |
| Otherwise sum of each spouse's limit; each treated as owning for any period either owned (715) [(b)(2)(B)] | OK ("during the period that either spouse owned the property") |
| Once every 2 years (716) [(b)(3)] | OK ("during the 2-year period ending on the date of such sale... any other sale... to which subsection (a) applied") |
| Surviving spouse: unmarried, spouse deceased, sale within 2 years after death, (b)(2)(A) met immediately before death (717-719) [(b)(4)] | OK |
| Nonqualified use after 2008 not excluded (721) [(b)(5)] | OK. Statute: periods "preceding January 1, 2009" excluded, so "after 2008" is equivalent. |
| Nursing-home rule (723) [(d)(7)] | OK (exists as described) |
| Not indexed (1069) | OK ($250,000 fixed in (b)(1); no indexing read) |

##### S49: 26 USC 1211(b) (LII, verbatim segments)
| Claim | Result |
|---|---|
| Losses allowed to extent of gains plus the lower of $3,000 ($1,500 MFS) and excess of losses over gains (695); $3,000 not indexed (1069) | OK |

##### S50: 26 USC 1212(b) (LII, verbatim segments)
| Claim | Result |
|---|---|
| Net capital loss carried to next year, long-term stays long-term (696) [(b)(1)(B)] | OK. Statute: "shall be a long-term capital loss in the succeeding taxable year". |
| Carry-forward reduced by amount allowed against ordinary income only up to "adjusted taxable income" (697) [(b)(2)(A)] | OK |
| ATI = taxable income plus allowed loss plus section 151 deduction "or any deduction in lieu thereof" (697) [(b)(2)(B)] | OK |
| 1200: senior deduction question under (b)(2)(B) | OK (provision exists as cited; the question itself is not a source claim) |
| Note, line 704 formula: "ATI is taxable income + the allowed loss" | Not a cited claim; it omits the section 151 amount that 697 includes. Flagged as an observation only (no source mismatch). |

##### S51: 26 USC 102(a)-(b) (LII, verbatim segments)
| Claim | Result |
|---|---|
| (a) quote at 744 | OK, exact: "Gross income does not include the value of property acquired by gift, bequest, devise, or inheritance." |
| Income from the property is income [(b)(1)] (744) | OK |

##### S52: 26 USC 36B (LII, verbatim segments; notes read via summariser)
| Claim | Result |
|---|---|
| Enhanced rules apply to taxable years "beginning after December 31, 2020, and before January 1, 2026" [(b)(3)(A)(iii), (c)(1)(E)] (778) | OK, quote exact in both |
| Applicable taxpayer: at least 100%, "does not exceed 400 percent" of poverty line [(c)(1)(A)] (779); ceiling lift ran to end of 2025 [(c)(1)(E)] | OK |
| LII text shows Pub. L. 119-21 as latest amendment, no extension (781) | OK (notes: most recent amendment Pub. L. 119-21, 4 July 2025; no note mentions extension) |
| Pub. L. 119-21 amends 36B "for taxable years beginning after 31 December 2026" [note to 71301]; amendments concern eligibility and "the end of the cap on repaying excess advance credits" [note to 71305] (783) | MISMATCH (see below) |
| Household income = AGI + section 911 exclusion + tax-exempt interest + untaxed Social Security [(d)(2)(B)] (784) | OK |
| Poverty line = most recently published as of first day of regular enrolment period [(d)(3)(B)] (785) | OK. "For 2026 coverage means the 2025 guidelines" is the spec's inference; HHS guidelines not read (spec says so). |
| 1064: 400% ceiling returns 2026 [S52] | OK |

##### S53: Rev. Proc. 2025-25 (irs.gov PDF, read in full by me with pdftotext: true verbatim)
Section 3 .01 table: <133% 2.10/2.10; 133-<150 3.14/4.19; 150-<200 4.19/6.60; 200-<250 6.60/8.44; 250-<300 8.44/9.96; 300-400 9.96/9.96. Section 3 .02: required contribution percentage 9.96%.
| Claim | Result |
|---|---|
| 2026 percentages from Rev. Proc. 2025-25 .01, up to 9.96% at 300-400% (780) | OK |
| Required contribution percentage 9.96% [.02] (780) | OK |

##### S54: 42 USC 402 (LII, verbatim segments via summariser, windows 0, 100k, 200k)
| Claim | Result |
|---|---|
| Reduction 5/9 of 1% per month for old-age benefit [(q)(1)(A)], 36 months then 5/12 of 1% for additional months [(q)(9)(A)] (630) | OK. Statute (q)(9)(A): "the first 36 months of the reduction period... and five-twelfths of 1 percent for any additional months". Verifier example 36*5/9 + 24*5/12 = 20% + 10% = 30%: arithmetic OK. |
| Rounding up to next multiple of $0.10 [(q)(8)] (634) | OK |
| Adjusted reduction period [(q)(7)] exists (635) | OK |
| Delayed credit 2/3 of 1% per month, first eligible after 2004 [(w)(1),(2),(6)(D)], 8% a year (638, 639) | OK; example 36 * 2/3% = 24% OK |
| No months from month of age 70 [(w)(2)(A)] (640, 1044) | OK ("prior to the month in which such individual attained age 70") |
| Credits applied from following January, except at 70 [(w)(3)] (641) | OK |
| Widow(er)'s benefit = deceased's PIA [(e)(2)(A)] (651) | OK |
| Delayed credits carry over; months counted up to month before death [(e)(2)(C)] (652) | OK (statute: benefit received "for the month prior to the month in which he died"; increment months include months of death year before the death month) |
| Limit: larger of deceased's reduced benefit and 82 1/2% of PIA [(e)(2)(D)] (653) | OK. Statute reduces to clause (i) amount "or (if greater)" clause (ii) 82 1/2% of PIA (PIA determined without regard to (C)). |
| Widow(er)'s reduction 28.5% at early retirement age, linear to 0 at retirement age [(q)(9)(B)] (654) | OK |
| Receives widow(er)'s benefit only to extent it exceeds own [(k)(3)(A)] (655) | OK |

##### S55: 42 USC 415 (LII, verbatim segments via summariser, window 0)
| Claim | Result |
|---|---|
| CPI-based, "rounded to the nearest one-tenth of 1 percent", "prepared by the Department of Labor" [(i)(1)(D)] (645) | OK. (i)(1)(D) compares the quarter's CPI to the most recent prior base quarter under (A)(ii) or, if later, the most recent cost-of-living computation quarter; spec's "third quarter of the previous computation year" matches the usual case. |
| Effective with December [(i)(2)(A)(ii)] (645) | OK |
| Low trust fund: lower of CPI or wage increase [(i)(1)(C)(ii)] (646) | OK (applies when OASDI fund ratio is under 15%/20% by year) |

##### S56: 42 USC 416(l) (LII, verbatim segments via summariser; credits end Pub. L. 108-203 confirmed)
| Claim | Result |
|---|---|
| Retirement age by year attaining early retirement age; early retirement age 62 (old-age, wife, husband), 60 (widow/widower) [(l)(1)-(2)] (604) | OK |
| Age increase factor: two-twelfths of months from January 2000 / January 2017 to December of the year [(l)(3)] (604) | OK; yields 2,4,6,8,10 months for 2000-2004 and 2017-2021 |
| Own table (607-615): before 2000 = 65; 2000-2004 = 65+2/4/6/8/10; 2005-2016 = 66; 2017-2021 = 66+2/4/6/8/10; 2022+ = 67; birth years 1937-; 1938-1942; 1943-1954; 1955-1959; 1960+ | OK, every row re-derived (birth year = year reaching 62 minus 62, with the 1 January rule noted) |
| Survivor table (619-625): ages at 60; birth years 1939-; 1940-1944; 1945-1956; 1957-1961; 1962+ | OK, every row re-derived |
| Earliest claim is "the month the person reaches 62" [(l)(2)] (632); (1041) | UNCLEAR (see below): (l)(2) defines the age (62 / 60), not the month of earliest entitlement |
| Earliest widow(er) age 60 [(l)(2)] (654, 1040) | OK |

##### S57: 20 CFR 404.2(c)(4) (govinfo.gov, CFR 2024 edition revised 1 April 2024; verbatim segments via summariser; ecfr.gov not read, see method)
| Claim | Result |
|---|---|
| "on the first moment of the day preceding the anniversary of his birth" (606) | OK. Source: "An individual attains a given age on the first moment of the day preceding the anniversary of his birth corresponding to such age." |
| 1 January birthday reaches 62 on 31 December of prior year, previous birth-year row (606, 1041) | OK (consequence of the rule, checked) |
Note: edition read is 2024, not "eCFR current" as us.md section 0 says. I did not confirm that no later amendment changed (c)(4); the eCFR page was not reached.

##### S58: 42 USC 1395r(i)(4) (LII, verbatim segments via summariser)
| Claim | Result |
|---|---|
| MAGI from taxable year beginning in second calendar year before [(B)(i)]; 2027 uses 2025, 2026 sets 2028 (811) | OK |
| MAGI = AGI plus tax-exempt interest (and some foreign income) [(A)] (812) | OK. Statute: AGI determined without regard to sections 135, 911, 931, 933, plus tax-exempt interest; "some foreign income" is a fair summary. |
| Joint return: the return's MAGI (812) | OK ("shall be to such return's modified adjusted gross income") |
| More recent year after death, marriage, divorce or "major life changing event" [(C)] (813) | OK. Source (C)(ii)(II): "or other major life changing events" (plural, specified in regulations); request must be made and income "significantly less". Spec's quoted singular is trivially different. |

##### S59: 42 USC 426(a) (LII, verbatim segments via summariser)
| Claim | Result |
|---|---|
| Hospital insurance for a person who "has attained age 65" and is entitled to benefits or meets the other tests [(a)] (798, 1042) | OK. Statute (a)(1) "has attained age 65"; (a)(2) entitled to monthly benefits, or would be entitled but for not having applied, or railroad retirement, etc. |

#### Counts
- OK: 61 claims
- MISMATCH: 2 (line 680 minor; line 783)
- UNCLEAR: 1 (line 632, with line 1041 the same point)
- NOT FETCHED: 0 (S57 was read on govinfo.gov rather than ecfr.gov; stated above)

#### MISMATCH details

##### M1. us.md line 680 (S47, minor)
Spec: "Married filing separately, where the base amounts are zero [S47 §86(c)(1)(C)]."
Source: (c)(1)(C) / (c)(2)(C): zero only for a taxpayer who "(i) is married as of the close of the taxable year ... but does not file a joint return for such year, and (ii) does not live apart from his spouse at all times during the taxable year." A separate filer who lived apart all year has $25,000 / $34,000.
Proposed fix, line 680:
- Old: `Married filing separately, where the base amounts are zero [S47 §86(c)(1)(C)].`
- New: `Married filing separately if the spouses lived together at any time in the year, where the base amounts are zero [S47 §86(c)(1)(C), (c)(2)(C)].`

##### M2. us.md line 783 (S52)
Spec: "Pub. L. 119-21 from 2027. It amends §36B for taxable years beginning after 31 December 2026 [S52, effective-date note to §71301]. Those amendments concern eligibility rules, such as lawful presence, and the end of the cap on repaying excess advance credits [S52 note to §71305]."
Source (LII notes to 36B, via summariser): the effective dates differ by section. §71301 (subsec. (e), lawfully present aliens): taxable years beginning after 31 Dec 2026. §71302 (strikes (c)(1)(B)): after 31 Dec 2025. §71303 (new (c)(5), (6); pre-enrolment verification): after 31 Dec 2027. §71304 (adds (c)(3)(A)(iii)): plan years beginning after 31 Dec 2025. §71305 (strikes (f)(2)(B), "limitation on increase of advance payments"): "applicable to taxable years beginning after Dec. 31, 2025". So "from 2027" is wrong for the repayment-cap change, which applies from tax year 2026. The note to 71305 is only a cross-reference to a note under section 35, and the page does not give 71305's subject line, so the phrase "cap on repaying excess advance credits" is not in the source text read.
Proposed fix, line 783:
- Old: `**Pub. L. 119-21 from 2027.** It amends §36B for taxable years beginning after 31 December 2026 [S52, effective-date note to §71301]. Those amendments concern eligibility rules, such as lawful presence, and the end of the cap on repaying excess advance credits [S52 note to §71305].`
- New: `**Pub. L. 119-21 amends §36B from 2026 to 2028.** The eligibility change in subsection (e), such as lawful presence, applies to taxable years beginning after 31 December 2026 [S52, effective-date note to §71301]. The repeal of the special rule in (c)(1)(B), and the removal of the limit on advance payments in (f)(2)(B), apply to taxable years beginning after 31 December 2025 [S52, notes to §71302 and §71305]. Pre-enrolment verification applies after 31 December 2027 [S52, note to §71303] and a special-enrolment exception to plan years beginning after 31 December 2025 [S52, note to §71304].`
(The 71305 wording should be re-read by the lead if the "(f)(2)(B)" description matters; the summariser quoted the LII note as "struck out subpar. (A) designation and heading and subpar. (B) which related to limitation on increase of advance payments".) Also retitle or drop "from 2027" in the bullet heading wherever it is referenced in section 19; the 400% ceiling statement at the end of the line stays correct (no note touches (c)(1)(A)).

#### UNCLEAR items (for the lead)
- U1. us.md line 632 and table line 1041 (S56 §416(l)(2)): the spec says "The earliest claim is the month the person reaches 62" citing (l)(2). (l)(2) only defines early retirement age as 62 (60 for widow(er)s); it says nothing about the month of earliest entitlement, which the spec's next bullet and Q23 treat as open. Question: reword line 632 to "The earliest age is 62 [S56 §416(l)(2)]" and keep the month rule under Q23, or leave as is since the "Open" note follows?

#### Dagger verdicts (items whose citations fall wholly or partly in S47-S59)
- 12.2 Full retirement age by year of birth (603, 606, 617): OK. Both tables re-derived row by row from §416(l) and the attainment rule.
- 12.3 Claiming before FRA (629): OK for the 5/9, 5/12, 36-month, rounding and example figures. Line 632 earliest-claim wording is UNCLEAR (U1).
- 12.4 Delayed retirement credits (637): OK.
- 12.6 Widow(er)'s benefit (650): OK.
- 12.7 Provisional income (666): OK after fix (M1 minor wording on the MFS exclusion; formulas, thresholds and the worked example all check).
- 13.1 Capital losses (694, 697): OK.
- 13.2 Section 121 exclusion (708, 717 surviving spouse): OK.
- 15.2 ACA premium tax credit: OK after fix (M2; the 400% ceiling, percentages, 9.96% and sunset dates all check).
- 16.2 IRMAA, "Which income" (809, 811): OK for the S58 claims (the threshold table and S60/S61 figures are outside my range).

### Citation check record: S60 to S67 (us.md, issue #70), read 2026-12-03

#### Method
Every source was fetched today straight from the cited official host with curl (browser user-agent; all returned HTTP 200), saved locally, and read as raw text: HTML pages by stripping tags (table cells kept in order), PDFs with pdftotext, the xlsx by unzipping the sheet XML and reading the cell values. So every figure below was read verbatim from the source file, not from a summariser. As a cross-check, WebFetch (a small-model summariser) was also run on S60 and S61; it agreed with the raw read on every figure, but only the raw read is relied on. No secondary or commercial site was used and nothing came from memory. Statements are checked at the place the spec cites. Arithmetic (sums, percentages, ranks) was recomputed from the xlsx values. Working copies are in the scratchpad folder `raw60/`.

#### Per-source tables

##### S60 CMS 2026 fact sheet
| Fetched | Claims checked (us.md line) and result |
|---|---|
| https://www.cms.gov/newsroom/fact-sheets/2026-medicare-parts-b-premiums-deductibles ; raw HTML, verbatim. Page text: "On November 14, 2025, ..." | L86 edition Nov. 14, 2025: OK. L806 standard Part B premium $202.90: OK ("$202.90 for 2026"). L807 deductible $283: OK. L815-824 whole IRMAA table (6 rows: individual and joint thresholds, IRMAA, total): all 36 figures OK; the inequality directions match exactly (<= $109,000 / > $109,000 and <= $137,000 / ... / > $205,000 and < $500,000 / >= $500,000; joint 218/274/342/410/750). L837 Part D has own IRMAA at the same thresholds: OK (Part D 2026 table uses $109,000/$137,000/$171,000/$205,000/$500,000 and $218,000/$274,000/$342,000/$410,000/$750,000). L838 MFS has own tiers: OK (<= $109,000; > $109,000 and < $391,000; >= $391,000). L815 "(on 2024 income)": see UNCLEAR U1. |

##### S61 CMS 2027 fact sheet
| Fetched | Claims checked and result |
|---|---|
| https://www.cms.gov/newsroom/fact-sheets/2027-medicare-parts-b-premiums-deductibles ; raw HTML, verbatim. "On November 17, 2026, ..." | L87 edition Nov. 17, 2026: OK. L806-807 $209.40 and $292: OK. L826-835 IRMAA table: all figures OK ($0.00/$209.40; $83.70/$293.10; $209.40/$418.80; $335.00/$544.40; $460.60/$670.00; $502.40/$711.80; thresholds 112/141/177/212/500k and 224/282/354/424/750k, inequality directions match). L837-838 Part D same thresholds and MFS own tiers: OK (MFS <= $112,000; > $112,000 and < $388,000; >= $388,000). L1060, L1152 (2027 Part B premium and IRMAA tiers are published): OK. L826 "(on 2025 income)": U1. |

##### S62 Census CB26-20
| Fetched | Claims checked and result |
|---|---|
| https://www.census.gov/newsroom/press-releases/2026/population-growth-slows.html ; raw HTML, verbatim | L88 title, Jan. 27 2026, release number CB26-20: OK. L851 "Vintage 2025 estimate for 1 July 2025", "release is CB26-20, 27 January 2026": OK. The release's Top Ten Most Populous States table (ranks 1-10: CA, TX, FL, NY, PA, IL, OH, GA, NC, MI) agrees with the ranks the spec gives for L854-855 (CA 1st, NY 4th, PA 5th, IL 6th, OH 7th) and with the GA/NC/MI figures: OK. |

##### S63 Census NST-EST2025-POP.xlsx
| Fetched | Claims checked and result |
|---|---|
| https://www2.census.gov/programs-surveys/popest/tables/2020-2025/state/totals/NST-EST2025-POP.xlsx ; raw xlsx cells, verbatim; "Release Date: January 2026" | L852 US total 341,784,857: OK. L853 nine no-wage-tax states AK 737,270 + FL 23,462,518 + NV 3,282,188 + NH 1,415,342 + SD 935,094 + TN 7,315,076 + TX 31,709,821 + WA 8,001,020 + WY 588,753 = 77,447,082 = 22.66% (spec 22.7%): OK. L854 CA 39,355,309; NY 20,002,427; PA 13,059,432; IL 12,719,141; OH 11,900,510; sum 97,036,819 = 28.39% (28.4%); ranks 1, 4, 5, 6, 7: OK. L855 GA 11,302,748; NC 11,197,968; MI 10,127,884; NJ 9,548,215; VA 8,880,107; sum 51,056,922 = 14.94% (14.9%): OK. L856 combined 225,540,823 = 65.99% (66.0%): OK. L857 each of the ten taxed states >= 8.88M = 2.60% of US (VA 8,880,107): OK; WA 13th (8,001,020; VA 12th above, AZ below): OK; AZ 14th 7,623,818 = 2.23% (2.2%): OK; every other state smaller than AZ (next TN 7,315,076): OK. L858 34.0% outside the set (1 - 0.6599 = 34.01%): OK. L866 etc not in this source. |

##### S64 Census release schedule
| Fetched | Claims checked and result |
|---|---|
| https://www.census.gov/programs-surveys/popest/about/schedule.html ; raw HTML, verbatim; "Page Last Revised - July 30, 2026" | L90 edition: OK. L851 "Vintage 2026 is scheduled for December 2026 and was not out on 2026-12-03": OK. Table "National and State population ... Latest Data Available 7/1/2025; Date of Next Release* December 2026 (7/1/2026 data)", and "The latest full vintage available is the Vintage 2025 estimates series." |

##### S65 FTB 2026 tax rate schedules
| Fetched | Claims checked and result |
|---|---|
| https://www.ftb.ca.gov/forms/2026/2026-540-tax-rate-schedules.pdf ; pdftotext, verbatim | L902-912 Schedule X (single) bounds 11,456 / 27,157 / 42,861 / 59,498 / 75,197 / 384,109 / 460,927 / 768,213 and rates 1, 2, 4, 6, 8, 9.3, 10.3, 11.3, 12.3: OK. Schedule Y (joint) 22,912 / 54,314 / 85,722 / 118,996 / 150,394 / 768,218 / 921,854 / 1,536,426: OK. (Checked also against the same schedules on S66: identical.) L900 "published by the FTB": OK. L920 "schedules apply when taxable income is over $100,000; below that the Tax Table": OK ("Use only if your taxable income on Form 540, line 19 is more than $100,000. If $100,000 or less, use the Tax Table."). |

##### S66 FTB Tax News October 2026
| Fetched | Claims checked and result |
|---|---|
| https://www.ftb.ca.gov/about-ftb/newsroom/tax-news/2026/10.html ; raw HTML, verbatim | L915 standard deduction $5,900 single, $11,800 joint: OK (table rows: single or MFS $5,900; joint, surviving spouse or HOH $11,800; 2025: $5,706 / $11,412). L916 personal credit $158 single and $316 joint: OK as the table rows read ("Personal exemption credit amount for single, separate, and head of household taxpayers $158"; "Personal and senior exemption credit amount for joint filers or surviving spouses $316"). The senior-credit part: see U2. L918 "in late December": OK, exact phrase: "The complete 2026 tax rates and exemption amounts will be available on FTB's website in late December." L918/L919 3.4% CCPI: OK ("from June 2025 to June 2026, was 3.4%"). L919 brackets, standard deduction and credits indexed by CCPI June to June: OK (the page lists "State income tax brackets; Filing requirement thresholds; Standard deduction; Certain credits" as updated annually on the CCPI). "2027 figures are not published": nothing on the page contradicts it. The page itself also prints the 2026 schedules (see S65, identical). |

##### S67 FTB 2025 Form 540 booklet
| Fetched | Claims checked and result |
|---|---|
| https://www.ftb.ca.gov/forms/2025/2025-540-booklet.pdf ; pdftotext, verbatim; Schedule CA instructions carry "(REV 04-26)" | L93 edition: OK. L866 state return uses the federal filing status: OK ("Use the same filing status for California that you used for your federal income tax return, unless you are an RDP"; the RDP exception is not relevant to the claim). L914 BHST 1% on taxable income over $1,000,000, same for every status: OK (line 62 worksheet: taxable income line 19 less $(1,000,000).01, times 1%; no filing-status split). L916 2025 $153 per personal, blind and senior: OK (Form 540 lines 7, 8, 9 each "X $153"). L917 2025 phase-out thresholds $252,203 single and $504,411 joint (HOH $378,310 not mentioned in spec), $6 per credit per $2,500 (the worksheet halves to $1,250 for MFS): OK, "Is Form 540, line 13 more than". L922 starts from federal AGI: OK (line 13 "Enter federal adjusted gross income (AGI) from federal Form 1040 or 1040-SR, line 11b"). L923 Social Security excluded: OK, Schedule CA line 6 ("California excludes U.S. social security benefits ... from taxable income"). L924 IRA, pension: OK, both line 4a/4b and line 5a/5b begin "Generally, no adjustments are made on this line" (with listed exceptions). L925 capital gains: OK, line 7a quotation exact ("No special rate for long term capital gains exists"). |

#### Counts (claims grouped as listed above)
OK: all claims checked except the two below. MISMATCH: 0. UNCLEAR: 2 (U1, U2). NOT FETCHED: 0.

#### MISMATCH details
None.

#### UNCLEAR items (for the lead; not decided)
- **U1 (us.md L815 and L826): income year attached to a CMS citation.** L815 reads "Part B, 2026 premiums (on 2024 income) [S60]" and L826 "Part B, 2027 premiums (on 2025 income) [S61]". The two CMS fact sheets do not state which tax year's income is used (they say only "modified adjusted gross income", and "taxable year" in the MFS sentence). The income year follows from S58 (second calendar year before), which L811 already cites. The numbers are right under that rule. Question: add S58 to those two cites (for example "[S58; S60]" and "[S58; S61]"), or leave as is?
- **U2 (us.md L916): the 2026 senior credit amount.** The spec says "Senior (65+): one more credit per person, at the personal amount [S66; S67 shows $153 ... in 2025]". S66 gives for 2026 only the personal credit ($158 single; $316 in the row labelled "Personal and senior exemption credit amount for joint filers or surviving spouses") and gives no separate 2026 senior figure. S67 (2025) shows senior at the same $153 as personal, so $158 per senior in 2026 is an inference, not a printed figure. The joint-row label mentions "senior", so it is not clear from S66 alone whether $316 is the per-spouse-pair personal credit (2 x $158, the reading the spec uses) or something else; 2025's $306 = 2 x $153 supports the spec's reading. Question: accept the inference (it is flagged as such in the text, and the FTB says full 2026 amounts follow in late December), or mark it explicitly "inferred" in L916?

#### † verdicts (items whose citations fall wholly or partly in S60-S67)
- **§16.2 IRMAA (L809-845): OK for my sources.** Every threshold, IRMAA and total premium in both tables matches S60 and S61 verbatim, with matching strict and non-strict inequalities. The "second calendar year before" rule rests on S58 (not mine). Only the U1 citation tidy-up is open.
- **§17.1 population and cut-off (L850-860): OK.** Every figure, rank and percentage is confirmed from S63 and recomputed; S62 and S64 statements confirmed.
- **§17.4 California (2026) (L899-931): OK after clarification of U2** (all rate schedules, BHST, standard deduction, personal credit, 2025 phase-out thresholds, 3.4% CCPI, "late December", Social Security exclusion and capital-gain treatment are verified; only the 2026 senior-credit amount is an inference). The leginfo statute text is not in my sources (stated NOT CONFIRMED in the spec itself).
- §17.3.1 Washington capital gains and §17.5 New York: not in my sources.

### Citation check record: S68 to S79 (us.md, worktree 70-us-citation-check), checked 2026-12-03

#### Method

I read us.md Conventions and section 0, then grepped for each of S68..S79 (word boundaries) and read the claims in 17.2 and 17.4 to 17.8, the section 19 table row (lines 1061-1062) and Q30-Q32. Every claim was checked against the source at the section or page cited, not against the spec's paraphrase.

Where I could, I downloaded the official file with curl and read it as text. That is a verbatim read of the real document. The curl downloads were: all PDFs (S70, S72, S73, S75, S76, S77, S78), and the HTML pages S71, S74 (gross-compensation, tax-forgiveness, brief-overview and net-gains pages) and S79. nysenate.gov (S68, S69) returned a Cloudflare challenge (HTTP 403) to curl, and I did not try to get round it. I read both through the WebFetch tool, which returns a small model's summary of the page. For S68 and S69 that is a summariser read, not verbatim. The tool refused long verbatim quotes, so it returned the rate tables as data. Every dollar amount and rate was compared number by number with the spec, and the base amounts were recomputed (see S68). Local text copies are in scratchpad/dl68/ (it201i.txt, pa40.txt, act2.txt, il1040.txt, il700t.txt, pub120.txt, oh.txt, ohrates.txt, pagross2.txt, paforg2.txt, brief2.txt, rec.txt).

No secondary or commercial site was used. The Pennsylvania Brief Overview and Net Gains pages are on the same pa.gov guide as the S74 URL (sibling pages). The Brief Overview page is named in S74's description but its URL is not in the S74 row.

#### Results per source

##### S68, NY Tax Law 601 (nysenate.gov), WebFetch summary (tables as data), not verbatim

| Claim (us.md line) | Result |
|---|---|
| 936-946: 2026 rates 3.9, 4.4, 5.15, 5.4, 5.9, 6.85, 9.65, 10.3, 10.9 and all 16 band limits, single (c)(1)(vii) and joint (a)(1)(vii) | OK. Every rate and bound matches; the statute's base amounts are consistent with the bands (for example 3.9% x 17,150 = 668.85, shown as $669; $332 + 4.4% x 3,200 = $473). The statute is introduced "for taxable years beginning after two thousand twenty-five and before two thousand twenty-seven". Note: the 2025 bounds in S70 p.33 are identical, so the bounds are unchanged from 2025 |
| 948: 2027-2032 rates 3.8, 4.3, 5.05, 5.3, 5.8, 6.85, 9.65, 10.3, 10.9, same bounds, (a)(1)(viii), (c)(1)(viii) | OK. Matches both tables |
| 950: 2033, top joint rate 8.82% over $2,155,350, (a)(1)(ix) | OK. Also now read: (a)(1)(ix) joint is 3.8, 4.3, 5.05, 5.3, 5.8, 6.85% to $2,155,350 (same bounds as 2027-32), then $143,107 + 8.82% over $2,155,350. (c)(1)(ix) single is 3.8, 4.3, 5.05, 5.3, 5.8, 6.85% to $1,077,550 (same bounds), then $70,983 + 8.82% over $1,077,550. This answers the Q30 "rest of 2033 table" point. Because it is a summary, a Verifier should re-read it |
| 951: no indexing provision in 601 | OK. I asked about the last 15,000 characters and the summariser found none. The first part is fixed-dollar tables. The summary is not exhaustive evidence of absence |
| 952: supplemental tax (d-5) above NY AGI $107,650; above $25,000,000 the whole income is taxed at 10.9% | OK. (d-5) is a recapture; the joint band starts at $107,650. For unmarried filers the (d-5) band starts at $80,650 and for heads of household at $107,650, but S70 p.33 (verbatim) says "If your New York adjusted gross income ... is more than $107,650" for all statuses, so $107,650 as the trigger agrees with the form. Above $25M AGI the supplemental tax is "10.90% of NY taxable income less the table tax", so the total is 10.9% of taxable income (S70 worksheet line 2: "Multiply line 1 by 10.9%"). Formula not checked in detail (the spec does not state one) |
| 961: capital gains taxed in same schedule, no preferential rate found | OK. No special rate seen. This is an absence claim and cannot be proved from a summary |
| S0 row 94: "revision 2025-07-11" | UNCLEAR-minor. The fetched page showed no revision date, so I could not confirm it |

##### S69, NY Tax Law 612 (nysenate.gov), WebFetch summary, not verbatim (page shows "most recent revision 2026-09-04", which matches S0)

| Claim | Result |
|---|---|
| 957: NY AGI starts from federal AGI, 612(a) | OK. "The New York adjusted gross income of a resident individual means his federal adjusted gross income" |
| 958: Social Security subtracted to the extent federally taxable, (c)(3-c) | OK. "to the extent includible in gross income for federal income tax purposes" (section 86) |
| 959: NYS, local and federal government pensions "subtracted in full", (c)(3) | OK with a wording note. Statute: (c)(3)(i) state and subdivisions, (ii) US, both "to the extent includible in gross income for federal income tax purposes"; no dollar limit. "In full" is not the statute's phrase. Optional wording: "Subtracted to the extent federally taxable, with no dollar limit" |
| 960: pension and annuity exclusion up to $20,000, age 59 1/2, (c)(3-a) | OK for the number and age: "attained the age of fifty-nine and one-half", "not in excess of twenty thousand dollars"; on a joint return it is computed as if each spouse filed separately. See U1 for what counts |

##### S70, NY IT-201-I (2025), verbatim (PDF, pdftotext)

| Claim | Result |
|---|---|
| 866: same filing status as federal (Item A, pdf p.4) | OK. "In most cases, you must use the same filing status you used on your federal return" (exceptions only for mixed-residency joint filers) |
| 959: line 26, NYS, local and federal pensions | OK. Pdf p.9 |
| 960: line 29, exclusion is $20,000, 59 1/2 | OK. "If Yes, and you were 59 1/2 before January 1, 2025 ... not more than $20,000"; "If you became 59 1/2 during 2025, enter only the amount you received after you became 59 1/2". Includes periodic and lump-sum IRA payments, periodic 457, 403(b) and 401(k) payments |
| 960: each spouse their own $20,000, unused part not transferable | OK. "neither of you can claim any unused part of your spouse's exclusion" |
| 954: standard deduction $8,000 single, $16,050 joint, 2025 | OK. Table: single (item C No) $8,000; MFJ $16,050 (also single-dependent $3,100, HOH $11,200, MFS $8,000). Dependent exemption is $1,000; no personal exemption is mentioned |
| 952: $107,650 threshold (p.33-34) | OK. Verbatim on p.33 |
| S0 row 96: "lines 26, 27, 29" | MISMATCH, minor. The 2025 instructions have no "Line 27" instruction (the lines run 25, 26, 28, 29, 30, 31). See M1 |

##### S71, NY DTF Recent legislation (HTML), verbatim

| Claim | Result |
|---|---|
| 949: "permanently reduced gradually over two years" from 2026; high-income rates extended through 2032; dated 18 Feb 2026 | OK. Text: "The personal income tax rates for certain brackets are permanently reduced gradually over two years beginning in tax year 2026. The temporary high income personal income tax rates are extended for five years through 2032." "Updated: February 18, 2026" |
| 1061: 2027-2032 NY rates [S68; S71] | OK (see S68) |

##### S72, PA Tax Reform Code of 1971 (palegis.us PDF), verbatim

| Claim | Result |
|---|---|
| 968: rate 3.07% flat, section 302 | OK. "at the rate of three and seven hundredths per cent", both resident and nonresident. No end date; last amended by Act 64 of 2023 (compiler's note) |
| 974: section 301 "compensation" excludes "payments commonly recognized as old age or retirement benefits paid to persons retired from service after reaching a specific age or after a stated period of employment" | OK. Verbatim, item (iii) of the "compensation" definition |

##### S73, PA 2025 PA-40 Instructions (PDF), verbatim

| Claim | Result |
|---|---|
| 968: p.1 3.07% | OK. "The state income tax rate for 2025 is 3.07 percent" |
| 972: p.6, on a joint return each spouse's income and losses are worked out separately | MISMATCH, minor (page). Verbatim text "The income and losses of a taxpayer and spouse must be determined separately. You may not offset the income of the taxpayer with a loss from the spouse" is on pdf p.7 (Joint Income - Joint Returns). Pdf p.6 and p.8 print footers "6 PA-40" and "8 PA-40"; p.6 has no such text. See M2 |

##### S74, PA DOR guide pages, verbatim (HTML)

Pages read: gross-compensation.html, tax-forgiveness.html, and the sibling pages brief-overview-and-filing-requirements.html and net-gains-losses-from-the-sale,-exchange,-or-disposition-of-property.

| Claim | Result |
|---|---|
| 971: eight classes of income; a loss in one class cannot reduce another; no carryback or carry-forward | OK. "Pennsylvania taxes eight classes of income"; "A loss in one class of income may not be offset against income in another class, nor may gains or losses be carried backward or forward from year-to-year" |
| 978: net gains from disposition of property are a class and taxed | OK. "Gains from the sale, exchange or other disposition of any kind of property are taxable"; the class list shows "Net gains or income from the dispositions of property" |
| 970: tax forgiveness "starts at" $6,500 single, $13,000 married, plus $9,500 per dependant | OK, with a wording note. Table 1: eligibility income up to $6,500 (no dependants) gets 100% forgiveness, falling to 10% at $8,750; each dependant adds $9,500 (16,000, 25,500 and so on). Table 2 (married) starts at $13,000, plus $9,500 per child (22,500, 32,000). The page names no year (the form links are 2024). "Starts at" could mislead: suggest "Full (100%) forgiveness up to eligibility income of $6,500 ..." |
| 975: employer-plan distribution exempt when from an eligible plan, age or service condition met, retired | OK. Source: "must come from an eligible Pennsylvania retirement plan and must be paid to persons retired from service after reaching a specific age or after a stated period of employment". The spec's three conditions are a fair expansion of the source's two. Early distributions are "taxable ... to the extent that the distributions exceed previously taxed contributions"; "Employee contributions to any retirement plan are always taxable as compensation" |
| 976: IRA exempt "so long as the taxpayer is not required to pay a penalty for early withdrawal" | OK. Verbatim; the page names PIT Bulletin 2008-01. I did not open the bulletin itself. A premature IRA/Roth IRA withdrawal is taxable above previously taxed contributions (cost recovery) |
| 977: Social Security not taxable | OK. "Retirement income, such as ... Social Security payments" is in the non-taxable table |

##### S75, IL 2025 IL-1040 Instructions, verbatim (PDF)

| Claim | Result |
|---|---|
| 987: rate 4.95% (What's New) | OK. "The Illinois income tax rate is 4.95 percent" |
| 988: $2,850 for 2025 | OK. "The personal exemption amount for tax year 2025 is $2,850" |
| 988: each person 65+ gets another $1,000 (line 10) | OK. "Multiply the number of boxes checked by $1,000" (line 10b). Not in the spec: the exemption is 0 for someone claimed as a dependent (Line C) whose base income exceeds $2,850 |
| 989: none if federal AGI over $500,000 joint or $250,000 otherwise | OK. "you are not entitled to an exemption allowance on Line 10" (covers all of line 10 including the 65+ amount) |
| 993: starts from federal AGI (line 1) | OK |
| 994: retirement income subtracted to the extent federally taxed (line 5) | OK. "federally taxed Social Security and retirement income ... qualified employee benefit plans (including railroad retirement and 401(k) plans) and IRAs or self-employed retirement plans ... government retirement ... state or local government deferred compensation plans"; no age test |
| 995: capital gains taxed at flat rate | OK (inferred). S75 does not say so. Gains are in AGI (line 1), and the only gain subtraction is employer securities (NUA) on line 5 |

##### S76, IL-700-T (2026), verbatim (PDF)

| Claim | Result |
|---|---|
| 987: "Tax rate 4.95%", "Effective January 1, 2026" | OK |
| 988: exemption $2,925 for 2026 | OK. "The income tax rate is 4.95 percent and the exemption allowance is $2,925"; the formula also uses $1,000 for a line 2 allowance |

##### S77, IL Pub. 120 (R-12/25), verbatim (PDF)

| Claim | Result |
|---|---|
| 994: qualified plans incl. 401(k), IRAs incl. Roth conversions, SEPs, governmental 457, Social Security, no age condition | OK. "an IRA (including amounts rolled over to a Roth IRA) or a self-employed retirement (SEP) plan"; attachment list names "converting a traditional IRA to a Roth IRA"; "a state or local governmental deferred compensation plan paid under IRC Section 457"; no age condition appears anywhere. A qualified plan is "defined in IRC Sections 402 through 408" |
| 994: quote "You may include early distributions from qualified plans and IRAs" | OK. Verbatim |
| 997 (Q31): defined-benefit pension | no change needed; Pub. 120 does not say |

##### S78, Ohio 2025 IT 1040 booklet, verbatim (PDF; pdf page equals printed page)

| Claim | Result |
|---|---|
| 1000: "law reference changes per H.B. 96, effective January 1, 2026" | OK. The text reads "Updated the following instructions to reflect law reference changes per H.B. 96, effective January 1, 2026" (pp. 29, 34, 58). "Accurate as of November 27, 2025" is also verbatim |
| 1003-1006: 2025 schedule, p.18 | OK as printed, but see U2. 0%, $26,050 to $100,000: $342.00 + 2.75% of the excess over $26,050; over $100,000: $2,394.32 + 3.125% of the excess over $100,000. "For 2025, Ohio has lowered the tax rate ... above $100,000 to 3.125%" |
| 1007-1011: exemption by MAGI, p.17 | OK. $2,400 / $2,150 / $1,900 / $0 at $750,000 or greater |
| 1012: no standard deduction | OK (absence). "Standard deduction" appears nowhere in the booklet |
| 1014: starts from federal AGI (p.16, line 1) | OK |
| 1015: taxable Social Security deducted, Schedule of Adjustments line 16 (p.20) | OK. "Deduct the amount on your federal 1040 ... line 6b" |
| 1016-1017: pensions, IRAs, 401(k)s taxed; capital gains taxed in the brackets unless business income | OK (inferred from AGI as starting point; business-income rules on pp. 10-11) |
| 1019: retirement income credit (p.28 and Table 2 p.44) | OK. Max $200 per return; $0-$500: $0; $501-$1,500: $25; $1,501-$3,000: $50; $3,001-$5,000: $80; $5,001-$8,000: $130; $8,001 or more: $200; requires MAGI less exemptions under $100,000, income received on account of retirement, and included in Ohio AGI |
| 1020: senior citizen credit $50 per return at 65+, same income condition | OK. Also requires not having taken the lump-sum distribution credit |
| 1021: joint filing credit "amounts not extracted" | OK. The amounts are on p.29 if the lead wants them: max $650, 20% / 15% / 10% / 5% of line 11 at MAGI less exemptions of 0-25,000 / 25,001-50,000 / 50,001-75,000 / 75,001-749,999; each spouse needs $500 of qualifying income; MAGI under $750,000 |

##### S79, Ohio Department of Taxation Annual Tax Rates (HTML), verbatim (fetched with curl, HTTP 200 today, 2026-12-03)

| Claim | Result |
|---|---|
| 1001, 1003: page covers 2005-2025; 2025 schedule | OK. "The following are the Ohio individual income tax brackets for 2005 through 2025." 2025: 0% to $26,050; $342 + 2.75% over $26,050; $2,394.32 + 3.125% over $100,000 (same as S78). Also "as of 2016, taxable business income is taxed at a flat rate of 3%" |
| S0 row 105 and line 1001: "returned 404 when retried 2026-12-03" | MISMATCH, minor. The same URL returned HTTP 200 and the full page today. See M3. No 2026 table is on it, so line 1001's conclusion (no 2026 schedule) still stands |

#### Counts

OK 57; MISMATCH 3 (all minor, wording or page references, no figure wrong); UNCLEAR 2 (plus one minor, S68 revision date); NOT FETCHED 0.

#### MISMATCH details

M1. us.md line 96 (S70 row). Old: "New York IT-201-I (2025), Instructions for Form IT-201: Item A; lines 26, 27, 29; standard deduction table; rate schedule p. 33". New: "... Item A; lines 26, 29; standard deduction table; rate schedule p. 33". Reason: the instructions have no line 27 text; no claim in the spec depends on it. The Social Security subtraction rests on S69 alone.

M2. us.md line 972 (and the S73 row, line 99). Old: "[S73 p. 6]" and "pp. 1, 6". New: "[S73 p. 7]" and "pp. 1, 7". Reason: the "Joint Income - Joint Returns" paragraph is on p.7 of the 2025 PA-40 instructions.

M3. us.md line 105 (S79 row) and line 1001. Old (row): "no page date; returned 404 when retried 2026-12-03". New: "no page date; read 2026-12-03 (HTTP 200); covers 2005-2025 only". Old (line 1001): "The Department's annual rates page covers 2005–2025 [S79]. The 2026 booklet and estimate forms returned 404, ..." New: no change needed beyond the row; the line is accurate, since the page has no 2026 table (the 404 applied to the booklet and estimate forms).

Optional wording (not a mismatch): line 959 "Subtracted in full" becomes "Subtracted to the extent federally taxable, with no dollar limit [S69 ...]". Line 970 "Starts at eligibility income of" becomes "Full forgiveness (100%) up to eligibility income of ... (phasing down 10 points per $250 above)".

#### UNCLEAR items (questions for the lead)

U1. NY pension exclusion scope (line 960 and model line 963). The spec adds all `PensionTaxable` + `Annuity` + non-government `DefinedBenefit` up to $20,000. S69 (c)(3-a) and S70 line 29 allow: periodic payments from employer plans (401(k), 403(b), 457, pension) and IRA/annuity distributions whether periodic or not; lump-sum distributions taxed under section 603 and S70's "lump-sum" 401(k)/403(b)/457 payments are not listed. Should the pack limit non-IRA employer-plan amounts to periodic withdrawals, or accept the simplification and state it in section 10? Also S70: "periodic distributions from government (IRC 457) plans" qualify, but a 457 payment from a NY State employer is not subtractable under line 26 (it goes through line 29).

U2. Ohio 2025 schedule arithmetic (line 1003-1006). Both S78 p.18 and S79 print "$342 + 2.75% of the excess over $26,050" up to $100,000 and "$2,394.32 + 3.125% over $100,000". $342 + 2.75% x $73,950 = $2,375.63, not $2,394.32. The 2024 row in S79 is $360.69 + 2.75% (which gives $2,394.32), so the $2,394.32 looks carried over from 2024. Also the 0% row up to $26,050 and the $342 base mean tax jumps by $342 at $26,050 (this is how the form is built: the example says "he owes $342 on the first $26,050"). The spec copies the sources faithfully. Which does the lead want in the pack: the printed $2,394.32 or the arithmetic $2,375.63? This changes tax over $100,000 by $18.69.

U3 (minor). S68 revision date "2025-07-11" could not be confirmed; the page text I could read showed no date.

#### Verdicts on dagger items touching S68-S79

- 17.5 New York heading dagger (rates, lines 933-946): OK. Numbers match the statute; read through a summariser, so a verbatim re-read is still advisable before the figures file is cut. Bounds also agree with the 2025 official schedule (S70 p.33).
- 17.5 Supplemental tax dagger (line 952): OK. The $107,650 threshold is confirmed verbatim by S70 p.33 and the $25,000,000 rule by the S70 worksheets. The formula is deliberately not modelled.
- 17.5 Pension and annuity exclusion dagger (line 960): OK after clarification (U1). The $20,000, 59 1/2 and per-person rules are confirmed in S69 and S70.
- 17.6 Pennsylvania heading dagger (968-978): OK after fix (M2, page number).
- 17.6 Classes of income dagger (971): OK. Verbatim.
- 17.6 Retirement income dagger (973-977): OK. Statute quote and the department's rules match.
- 17.7 Illinois Retirement income dagger (994): OK. Verbatim from Pub. 120 and the IL-1040 instructions.
- 17.8 Ohio heading dagger (999-1022): OK after fix (M3) and with U2 open.

### Citation check, S80-S88 (issue #70), read 2026-12-03

#### Method
Each source was opened today with curl (browser User-Agent) and read as raw text (HTML stripped, or pdftotext for PDFs), so the quotes below are verbatim from the official copy. The WebFetch tool only returned a summariser's paraphrase (125-character quote limit), so I used it only as a first look and did not rely on it. Files were saved under scratchpad/dl (not in the repo). No secondary or commercial sites were used. The one exception to a clean read is Texas (S86), which could not be fetched. Line numbers are those of docs/rules/us.md in the 70-us-citation-check worktree.

#### S80 to S83 (Washington, Tennessee)
| Source | Fetched | Claims checked (us.md line) and result |
|---|---|---|
| S80 RCW 82.87.040 | Yes, app.leg.wa.gov `?cite=82.87.040&full=true`, verbatim | L889 "7% of WA capital gains" OK: "(1)(a) Beginning January 1, 2022 ... seven percent multiplied by an individual's Washington capital gains". L889 "plus 2.9% of the part above $1,000,000, from 1 Jan 2025" OK: "(b) Beginning January 1, 2025 ... 2.90 percent multiplied by the portion of an individual's Washington capital gains exceeding $1,000,000". L889 "top rate is 9.9%" OK (7+2.9). L896 "No carry-forward of a Washington loss was read. Proposed: none." see UNCLEAR U1 (the text was read and answers it). L897 $1M per individual vs household: see U2. |
| S80 RCW 82.87.050 | Yes, verbatim | L892 and L739 real estate exempt OK: "(1) All real estate transferred by deed, real estate contract, judgment, or other lawful instruments that transfer title ...". L892 retirement accounts OK: "(3) Assets held under a retirement savings account under Title 26 U.S.C. Sec. 401(k) ..., 403(b) ..., 457(b) ..., an individual retirement account ... 408 ..., a Roth individual retirement account ... 408A ... or a similar retirement savings vehicle ... that penalizes withdrawa[l]". |
| S80 RCW 82.87.060 | Yes, verbatim | L890 OK: "(1) A standard deduction of $250,000 per individual, or in the case of spouses or domestic partners, their combined standard deduction is limited to $250,000, regardless of whether they file joint or separate returns. The amount of the standard deduction shall be adjusted pursuant to RCW 82.87.150". Base $250,000, indexed OK. |
| S81 DOR "Do you owe capital gains tax?" | Yes, dor.wa.gov HTML, verbatim | L890 OK. Table "Tax Year 2022 2023 2024 2025 2026 / Standard Deduction 250,000 262,000 270,000 278,000 290,000". $278,000 (2025) and $290,000 (2026) match. L891 "2027 figure was not published on the page read" OK (page shows to 2026 only). |
| S82 DOR Summary of 2026 Legislation | Yes, PDF downloaded from dor.wa.gov, pdftotext, verbatim | L895 p. 7: "HB 1376 Capital Gains Tax Prepayment ... The bill also modifies the definition of "federal net long-term capital gain" used to calculate a taxpayer's Washington long-term capital gains." OK, it is on printed page 7 (footer 7 follows it). L1063 p. 11 OK: ESSB 6346, Chapter 238, Laws of 2026; "The income tax rate is 9.9%"; "The standard deduction is $1 million per individual. For spouses or state-registered domestic partners, the combined standard deduction is also $1 million, regardless of filing joint or separate returns."; "The bill took effect on March 30, 2026. However, the income tax only applies to income earned in 2028 (collected in 2029) and thereafter." The spec's quoted fragment `"the income tax only applies to income earned in 2028 … and thereafter"` is a fair elision of that sentence (the elided words are "(collected in 2029)"). Page 11 OK (starts "Income Tax / ESSB 6346", footer 11). |
| S83 TN Hall Income Tax Manual | Yes, tn.gov PDF (curl 200 on second try; the first try reset), pdftotext, verbatim | L880 OK: "The Hall income tax was fully repealed for tax years beginning on or after January 1, 2021." and "The Hall income tax is fully repealed for any tax year that begins on or after January 1, 2021." Also "a tax on income derived from dividends from stock and interest on bonds". The spec's quoted phrase "fully repealed for tax years beginning on or after January 1, 2021" matches the first sentence word for word. "never applied to wages": the manual says the tax is on dividends and interest, so consistent (it does not literally say "never wages"). OK. |

#### S84 to S88 (no-tax states)
| Source | Fetched | Claims checked and result |
|---|---|---|
| S84 FL brochure GT-800025 | Yes, floridarevenue.com PDF, pdftotext, verbatim (opened in full, not just an excerpt) | L876 OK: "Florida does not impose personal income tax, inheritance tax, gift taxes, or tax on intangible personal property." (Tax Information for New Residents, p. 2.) |
| S85 NV "Income Tax in Nevada" | Yes, tax.nv.gov HTML, verbatim | L877 "no personal income tax" OK: "The State of Nevada does not impose a state income tax on individuals". L877 "Const. Art. 10 §1 bars one": not on the page (no mention of constitution). See U3. |
| S86 TX Const. Art. 8 §24-a | NOT FETCHED. statutes.capitol.texas.gov is a JavaScript viewer; both the docviewer URL and /Docs/CN/htm/CN.8.htm return only a title/navigation shell (curl and WebFetch); /Docs/CN/pdf/CN.8.pdf returns the same HTML shell; tlc.texas.gov/docs/legref/cn.pdf returned 404. A fetch of a non-official mirror was refused by the permission system and I did not pursue it. | L881 NOT FETCHED. |
| S87 AK DOR annual report 2021 | Yes, tax.alaska.gov HTML, verbatim (Retrospect section) | L875 OK: "1980 – The Legislature repealed the parts of AS 43.20 that impose the individual income tax and retains the exemption for S-Corporations." Matches "repealed by the 1980 Legislature (AS 43.20)". Note it is the corporate income tax chapter; the report does not say "no individual income tax today" in so many words, but the 1980 repeal is the cited claim. |
| S88 SD DOR individual taxes | Yes, dor.sd.gov HTML, verbatim | L879 OK: "South Dakota is one of seven states that does not impose a state income tax." |

#### Counts
Claims checked: 22 (S80: 8, S81: 2, S82: 3, S83: 1, S84: 1, S85: 2, S86: 1, S87: 1, S88: 1; Washington claims in §13.3, §17.3 table, §17.3.1, §19).
OK: 17. MISMATCH: 0. UNCLEAR: 4 (items U1 to U4 below; these are sub-points of claims that are otherwise OK). NOT FETCHED: 1 (S86 Texas, L881).
Table-text updates (not mismatches): the "Confirmed how" text for AK, FL, NV, SD (L875 to L879) and the S84 to S88 rows of §0 (L110 to L114) say "search excerpt only / not opened"; all four were opened in full today. Suggested wording below.

#### MISMATCH details
None on figures. No rate, threshold or deduction figure in my sources differs from the spec.

#### Suggested table-text updates (optional, for the lead)
- L110 S84: "**search excerpt only**" -> "read in full 2026-12-03 (p. 2)". L111 S85, L113 S87, L114 S88: same. L112 S86: unchanged (still not opened).
- L875 Alaska last column: "Department page via search excerpt; not opened" -> "Department annual report, read". L876, L877, L879: likewise "Department brochure/page, read".
- L886 / §9 Q27 "the Citation Checker should open each page listed as not opened": done for AK, FL, NV, SD; TX remains.

#### UNCLEAR items (questions for the lead)
- U1 (L896): "No carry-forward of a Washington loss was read. Proposed: none." RCW 82.87.040(3), which is in S80, does answer this: "If an individual's Washington capital gains are less than zero for a taxable year, no tax is due under this section and no such amount is allowed as a carryover ... " with one narrow exception: a federal loss carryforward directly attributable to losses from sales allocated to Washington under RCW 82.87.100 is included; and "An individual may not include any losses carried back". The proposal (none) agrees with the statute. Should the spec now cite it (e.g. "No carry-forward: RCW 82.87.040(3) [S80]")? Not decided by me.
- U2 (L894, L897): the model formula applies the $1,000,000 threshold per household, and Q28 says per individual vs household was not settled. RCW 82.87.040(1)(b) says the additional 2.90% applies to "the portion of an individual's Washington capital gains exceeding $1,000,000", i.e. text is per individual (unlike the standard deduction in .060, which has an explicit spouse-sharing rule). The cited text read does appear to settle it as per individual. Lead to decide whether to change the model line and Q28.
- U3 (L877): "Const. Art. 10 §1 bars one" is attributed to S85 but the Nevada page does not mention the constitution. Either cite another source (Nevada Constitution, not on the list) or drop the clause. Not decided by me.
- U4 (L895): "The tax starts from the federal net long-term gain" is cited to S82 p. 7 only for the 2026 change to the definition. That part is OK. The base statement (that the tax starts from the federal net long-term capital gain) lies in RCW 82.87.020, which is not in S80 (040/050/060). Question: is a citation to 82.87.020 wanted? I did not open it (outside my assigned sections).

#### † verdicts
- §17.3.1 Washington's capital gains excise tax †: OK after fix as to the sources in S80 to S82: all rates (7%, 2.9% above $1,000,000, 9.9% top), the $250,000 base, shared deduction, $278,000 (2025) and $290,000 (2026), exemptions, and the 2028 income tax facts check out. Open points are U1 and U2 (wording of loss/carry-forward and per-individual $1M), not factual errors. Treat as OK, with U2 for the lead's call.
- §17.3 table, Washington row (L882): OK.
- §19 row for 2028 Washington income tax (L1063), part of the scheduled-changes list: OK (S82 p. 11).
- §17.3 table no-tax rows (not marked †, but the †-marked §17.1 total depends on them): AK, FL, NV, SD, TN OK; TX NOT FETCHED, so the Texas row stays unverified.

---

# Citation check of the US state research (#73, PR #97)

Checked by the Citation Checker, independent of the Rule Researcher. Scope: `docs/rules/us.md` §0 rows S89 to S140 and the changed S68, S69, S70 and S86; §17.1 and §17.3; §17.5 New York; §17.7 Illinois; §17.10 to §17.14; and the new §9 Q43 to Q57. Main's "Decided (lead, 2026-12-03)" lines were not touched. Same method as above: each source opened from the official host the spec names, each worked example and table row recomputed.

## Sources fetched and not fetched

Fetched and read in full where it matters (PDF through `pdftotext -layout`, HTML through a tag stripper): S68 to S70, S86, S89 to S140 as far as they bear on the new text, and S98 (the Title 26 release point). Page numbers in the spec were checked against the printed page number for S99, S112, S113 and S135, and against the PDF page for the rest (S121 printed = PDF − 2; S135 printed = PDF − 6).

Not fetched or only partly read:
- New Hampshire hosts (403 to automated requests, no other official copy found): the NH claims in §17.x rest on the sources that could be read.
- North Carolina General Assembly statute pages (ncleg.gov, 403): the S.L. 2023-134 triggers were read from the other official copies.
- Michigan (michigan.gov 403, legislature.mi.gov refused): §17.12 states no rules, so nothing depends on them.
- New Jersey Legislature (njleg hosts) and Illinois General Assembly (ilga.gov): refused. N.J.S.A. 54A:2-4 was not read (Q58).
- S109 (Georgia): 403 to curl; read only through a fetch summary, so the exact words are not verified (Q61).
- The Georgia OPB 1 December determination: not found on opb.georgia.gov (home and budget pages checked); the 2026 step to 4.99% rests on HB 463 as enrolled.

## Tally

About 52 sources checked.
- OK: every figure, rate, threshold, date and worked example in scope. All arithmetic reproduced: NY §601 tables and the (d-5), (d-6), (d-7) supplemental tax ($7,182.75 and $6,180.70), the $20,000 pension exclusion, GA HB 463 ladder (4.99% for 2026, then −0.125 point a year, with +$750 and +$375 to the thresholds), NC 3.99%, NJ schedules ($1,154.50 against $1,155.00 printed), VA schedule, standard deduction and age deduction (state tax adjustment $257.50 by formula against $259 printed, already Q52c).
- MISMATCH: 13 text fixes, none a figure of tax (all page references or wording).
- UNCLEAR: 5 items, now Q58 to Q62.
- NOT FETCHED: as listed above.
- Michigan §17.12: confirmed it claims no rules.

## MISMATCHes fixed in us.md

1. S99 and S112 (§0 rows, and the personal exemption and `[S99 p. 8; S106 §1]` citations): the What's New item is on p. 9, not p. 8. Four places changed to p. 9.
2. Georgia retirement exclusion split between spouses: `[S99 p. 24]` changed to `[S99 pp. 21, 24]` (the rule is on p. 21).
3. Georgia $1,300 addition: "existed up to 2022" changed to "is listed for 2021 and 2022 [S111]; none is listed from 2024" (S111 says only "no changes" for 2023; Q62).
4. `[S113 p. 17; S119 Q15]` changed to `[S113 p. 17; S119 Q14, Q15]` (both answers apply).
5. New Jersey 401(k): the sentence now says contributions from 1984 on were not taxed unless over the federal elective deferral limit, so withdrawals are fully taxable except for pre-1984 or over-the-limit contributions [S121 pp. 13–14; S124 p. 14].
6. Virginia: tax rate schedule cite p. 11 changed to p. 13; the filing threshold cite p. 10 changed to p. 11; `[S135 p. 11 line 17; worksheet p. 12]` changed to `[S135 p. 13 line 17; worksheet p. 12]`; age deduction `S135 pp. 9–10` changed to `pp. 9–11` (the born-on-or-before-1-January-1939 rule is on p. 11).
7. New York supplemental tax: "(5.5% × T − table tax) × fraction" changed to "(5.5% joint, 6% single, × T − table tax) × fraction"; the single rate had been left out.

## UNCLEAR items, added to us.md §9

Q58 (NJ tax at or below the filing threshold is an inference), Q59 (NJ medical deduction, other deductions and $1,500 dependant exemption not stated or listed in §10), Q60 (NY head of household supplemental tables and the $3,100 and $11,200 standard deduction rows), Q61 (Georgia: unused-amount rule, S100 line 4, and the lost strike-through in S101), Q62 (when the Georgia $1,300 addition ended).

## Dagger (†) items for the lead's reading

- §17.10 Georgia ladder, 2026 step to 4.99%: OK against HB 463 as enrolled; the 1 December OPB determination itself was not found, so the first conditional step is unconfirmed by an official determination. Please read with Q61(c).
- §17.5 New York supplemental tax and the $20,000 exclusion: OK after fix 7; Q56 and Q60 remain the lead's calls.
- §17.13 New Jersey: figures OK; the filing-threshold cliff is the Researcher's inference (Q58) and sits inside the lead's reading of the tax at low income.
- §17.12 Michigan: no rules claimed; nothing to read.
