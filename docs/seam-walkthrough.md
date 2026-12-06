# Seam walk-through (docs/07 Appendix E)

The Orchestrator's walk of the 19 cases in docs/07 Appendix E through the traits in docs/07 §6, done on 2026-12-02 for issue #17 before the core seam PR (docs/07 §16.3, §17 M1 exit). The UK cases use the UK rule spec, part 1 (`docs/rules/uk.md`, §2–§9). The US cases use the vendored eelozano engine (`vendor/eelozano/`), from which the traits were generalised.

The UK rule spec part 2 (PR #19) added six more findings, S9–S14; section 3 settles them. The walk found six places where the traits as written in draft 3 can't express a case. Each is changed in docs/07 draft 4. One more case is reworded because the spec contradicted itself, not the traits. The changes are listed first; the cases follow.

## 1. Changes to the seams

| # | Problem found | Cases | Change in docs/07 draft 4 |
|---|---|---|---|
| C1 | A per-person allowance used by two accounts in one period is granted twice: each `characterise` call sees the state from before settle (uk.md §8 S1). The same shape breaks relief at source reaching `tax` (S5). | 1, 4 | **State within a period** (§6.1). In one period the core applies each hook's effects as soon as the hook returns, in pipeline order, so every later hook sees them. Inside settle, each solver trial works on a scratch copy of the state, calls `characterise` in a fixed order (the drawdown order, then account id), and is thrown away. Only the final trial's copy is kept. Hooks stay pure functions of their arguments (R3), and trial calls leave no trace. No signature changes. |
| C2 | Nothing runs after settle and growth, so the MPAA can't be tested in its trigger year (S3), and the US pack has no way to record a year-end balance for the next year's required withdrawal (case 10 assumed it could). | 2, 10 | A new hook, **`end_period(ctx, accts, income) -> PeriodEnd { effects, warnings }`**, called after charge-and-grow with the closing balances and the period's settled income. `ContributionRequest` carries the **months** in which the contribution accrued, so a test after a mid-year trigger can count only the later months. |
| C3 | A fill target ("top of the basic-rate band", "personal allowance", the ACA MAGI ceiling) is pack law, but the core is the one that fills it, and nothing tells the core how far away the target is. eelozano's MAGI target was a number the user typed; `TargetId` makes it the pack's. | 7, 9 | A new hook, **`target_room(ctx, target, person, income) -> f64`**: how much more `PensionTaxable` income the person (or household) can have before reaching the target. Used by `FillTarget` in drawdown (§7.4) and in conversions (§7.8). |
| C4 | `entitlement_streams()` is computed once, with no state, but a DB commutation lump sum's tax-free part depends on the lump sum allowance left on the date it is paid, which earlier withdrawals may have used. | 5 | A new hook, **`characterise_entitlement_lump(ctx, lump) -> IncomeParts`**, called in step 3 of the period in which the lump sum is paid. |
| C5 | `SurvivorChanges` was a name with no shape, so neither "passes on the ISA" nor any treatment of an inherited pension could be written down. When `on_death` runs was not stated. | 6 | **`SurvivorChanges { accounts: [(AccountId, Succession)], effects, warnings }`**, where `Succession` is `Retitle { owner, kind, pack }` or `MoveInto(AccountId)`. Every account the deceased owned must be listed (a pack test checks this). `on_death` runs at the end of the period of death, and its changes apply from the next period. |
| C6 | The pipeline debited one-time outflows (debt overpayments, purchases) in step 3, before step 7's conversions and annuity purchases, so tax-free cash taken in a period could not pay a debt in the same period. | 14, 17 | Step 3 keeps one-time **inflows** and property **sales**. One-time **outflows** that name an account (overpayments, property purchases, lump sums out) move into step 7, after conversions and annuity purchases. A named account that is short pays what it holds, and the rest comes through the drawdown order in settle. |

**Smaller decisions, no trait change:**
- **S4, the crystallised part of a pension.** `UkAccountFacts::crystallised` stays an **amount** as at the account's observation, because that's what a user knows. `initial_state` turns it into a **share** of the balance, and pack state keeps the share. Growth and fees then fall on both parts in proportion, and `characterise` and `annuity_purchase` update the share from the balance they see in `AccountView`.
- **S5, contributions reaching `tax`.** Covered by C1: `contribute`'s effects are applied before settle calls `tax` in the same period. Per-year accumulators in pack state are keyed by `PeriodCtx::tax_year`, so no start-of-year hook is needed.
- **S2, taking tax-free cash on a date.** No new seam. The UK pack offers one conversion pair, from a DC pension or SIPP to a `Cash` account, for **tax-free cash only** (§7.8): `characterise_conversion` returns `PensionTaxFree` and designates three times that amount to drawdown. The same pair with the "tax-free amount only" target expresses "take my 25% at 60". Designating to drawdown without taking anything is not offered (a limitation).
- **S7, targets that depend on the access method.** No new seam. `targets()` stays one list per pack. The UK pack's `validate` rejects a `FillTarget` on "tax-free amount only" that draws from an account set to UFPLS, with an issue that names the account.
- **S6, inherited pensions.** C5 makes either answer expressible. The lead decided on 2026-12-02 that the UK pack models a beneficiary's drawdown account (see section 5); this answers uk.md §9 Q15.
- **S8, Scottish status per person.** Not changed. The region is per household, and a household with one Scottish taxpayer and one other is a limitation (§15.3).

## 2. The cases

Notation: steps are the docs/07 §7.1 pipeline as amended (step 3 now holds inflows only, step 7 ends with named outflows, step 10 ends with `end_period` and `on_death`). "State" means the pack state the hook reads through `PeriodCtx`.

### UK

**1. A partly crystallised pot at the allowance cap.** *Expressible after C1.*
1. Step 6 `access`: both pots `Open` (owner past NMPA).
2. Settle, each trial on a scratch copy: `tax` on the income so far, then the drawdown order asks pot A, then pot B.
3. `characterise(ctx, A, gA)`: reads `lsa_used`, `lsdba_used` and A's crystallised share. Returns `PensionTaxFree` *T*A = min(0.25 *g*A, LSA left, LSDBA left) and `PensionTaxable` the rest. Effects: `lsa_used += T`A, `lsdba_used += T`A, A's share; `mpaa_triggered` if not set (UFPLS).
4. The core applies them to the scratch copy. `characterise(ctx, B, gB)` now sees the smaller allowance, and its tax-free part is capped by what is left. The excess is `PensionTaxable`.
5. `tax` on the trial income. The solver repeats until it converges. The final trial's copy becomes the state.
- Tax lines: personal allowance, basic and higher rate on NSND (`PensionTaxable`), per person. The inspector shows "lump sum allowance remaining" from the state view.

**2. The MPAA, then a contribution.** *Expressible after C2.*
- Year 1: a UFPLS in settle. `characterise` returns the effect `mpaa_triggered = Some(m)`, where *m* is the period's first month in which the account is open and the owner has retired (uk.md §3.7; withdrawals have no month of their own). Applied at once (C1).
- Year 1, `end_period`: the year's money purchase inputs in *m* and later months (#348; uk.md §3.7), from the contributions recorded in state with their months (C2), are compared with £10,000.
- Year 2, step 2: `contribute` records the gross inputs (employee and employer) by tax year. `end_period` finds `mpaa_triggered` set and the year's inputs above £10,000, and raises `uk.mpaa_exceeded`. Part 2 of the UK spec adds the annual allowance charge. 1.0 raises a warning and computes no charge until then.
- Tax lines: none from the test itself.

**3. A Scottish taxpayer with savings and dividend income.** *Expressible.*
- Step 5 `characterise_growth` returns `Interest` and `Dividends` per person. Earnings and pension come from streams.
- Settle: `tax(ctx, income)`, with `ctx.region = "sct"`. NSND uses the Scottish bands; savings and dividends use the UK limits and allowances (uk.md §2.9).
- Returns lines for each band and a `Margin` for each person.
- Open legal points for the pack, not the seam: uk.md §9 Q5 and Q6.

**4. Relief at source for a higher-rate taxpayer.** *Expressible after C1 (S5).*
- Step 2: `contribute` returns `ContributionResult { to_pot: g, cost_to_member: 0.8 g }` and the effect `ras_gross[person][tax_year] += g`, applied at once.
- Settle: `tax` reads `ras_gross` for the tax year, raises the basic and higher rate limits by *g*, and lowers adjusted net income by *g*.
- Tax lines: the bands with the extended limits. The inspector shows the extension.

**5. A defined-benefit pension with commutation and a bridging amount.** *Expressible after C4.*
- `prepare` resolves the entitlement: a stream from the scheme's start date; a bridging stream that ends at the `uk.state_pension_age` milestone; and a one-time lump sum on the start date.
- Step 1: the streams accrue as `DefinedBenefit`.
- Step 3: `characterise_entitlement_lump(ctx, lump)` reads `lsa_used` and `lsdba_used`. It returns `PensionTaxFree` up to what is left and `PensionTaxable` for any excess, with the allowance effects.
- Settle taxes the period. The commutation rate and its limits are UK spec part 2.

**6. Death before 75 with a surviving partner (reworded in draft 4).** *Expressible after C5.*
- The end of the period of death: `on_death(ctx, deceased)` returns:
  - for each of the deceased's ISAs, `MoveInto(the survivor's ISA)` or `Retitle { owner: survivor, kind: uk.isa }`, with an effect that records the additional permitted subscription, which doesn't use the survivor's own limit;
  - for each pension account, `Retitle { owner: survivor, kind: uk.beneficiary_drawdown, pack: { tax_free: true } }`: its withdrawals are `PensionTaxFree` (death under 75), and it never triggers the MPAA (decided by the lead, 2026-12-02; uk.md §9 Q15).
- From the next period: one person's bands and allowances. The deceased's are theirs for the whole tax year of death (uk.md §6.4).
- Tax lines: the survivor's only, from the next period.

**7. A couple filling bands.** *Expressible after C3.*
- A phase `FillTarget { target: uk.personal_allowance, person: A }`.
- Settle: the core asks `target_room(ctx, uk.personal_allowance, Some(A), income)`, which returns A's unused allowance. It draws that much from A's pensions through `characterise`, while B's earnings use B's own allowance.
- `Margin` per person.

**8. A scheduled change inside the plan.** *Expressible.*
- `FiguresTimeline::scheduled` holds `nmpa = 57 from 2028`, not indexed. Step 6 `access` reads the figure for `ctx.tax_year`, so it is `Open` from 55 and `Closed` again from April 2028 for someone aged 55 or 56 then.
- `milestones` emits the 55th birthday with a note, and the 57th birthday. The milestone test in §6.1 is amended to allow a milestone to note a later change.

### US

**9. A Roth conversion to a bracket, with the tax paid from a chosen account.** *Expressible after C1 and C3.*
- Step 7: the policy is `FillTarget { target: us.top_of_12, person: None }`. The core calls `target_room(ctx, us.top_of_12, None, income so far)`. The income so far is the streams, required withdrawals, interest and gains.
- It converts that amount, capped by the balance. `characterise_conversion(ctx, trad, roth, x)` returns `PensionTaxable` (ordinary income), and the effects are applied.
- Settle: the extra tax is `tax(with) − tax(without)`, two pure calls. It is paid first from `pay_tax_from`, then by the drawdown order.
- The solver's trials run on scratch copies (C1), so they leave no trace.

**10. A required withdrawal in the first period.** *Expressible after C2.*
- Period 0: step 4 `required_withdrawals(ctx, accts)` reads the prior year-end balance from `UsAccountFacts::prior_year_end_balance`. If that is absent, it uses the observation balance and raises `us.rmd_prior_balance_estimated`. This is a change from eelozano, which takes no distribution in the first period.
- Every period, `end_period(ctx, accts, income)` records each pre-tax account's closing balance in state as the next year's prior year-end balance.
- Later periods read it from state.

**11. A move between states in retirement.** *Expressible.*
- `Scenario::moves` sets `ctx.region` per period. The region in force at the end of the period applies to all of it (§7.7).
- `tax` takes state tax from the region's figures.

**12. A stub first period with year-to-date facts, and one without.** *Expressible.*
- `PeriodCtx` carries `fraction`, the stub's share of the year.
- Without year-to-date facts, `tax` scales the brackets by `fraction` and raises `stub_year_prorated`.
- With them, `initial_state` seeds the year-to-date income, tax and contributions, `tax` counts them first against the full year's figures, and raises no warning.

### Events, with either pack

**13. A child at university, switched off in one scenario.** *Expressible.*
- `compose` applies the scenario's `EventOverride { enabled: false }` and hands the engine two different flat event lists. `resolve_timeline` places the `AtAge(dependant, 18)` start.
- Step 1 accrues the `Flow` as essential spending. No pack hook.

**14. A mortgage cleared early from a tax-free lump sum.** *Expressible after C6 and the S2 conversion pair.*
- Step 7: a UK conversion `{ from: sipp, to: cash, rule: Fixed(x), start = end = the date }`. `characterise_conversion` returns `PensionTaxFree`, designates three times *x* to drawdown, and has the allowance effects.
- Step 7, after the conversion: the `Overpay { ClearInFull, from: cash }` is debited after the cash has landed.
- The debt schedule was computed before simulation with the clearance on the event date, so `DebtCleared` is a fixed month. The second event, anchored to it, applies `ScaleContribution` from then, and `contribute` applies the limits.

**15. Care in the last three years of life.** *Expressible.*
- `BeforeDeath { who, months: 36 }` resolves from `PersonPolicy`'s life expectancy. A second scenario with a different age moves it.
- The dates are the same on every path (R26). No pack hook.

**16. Part-time work from 60.** *Expressible.*
- `ScaleStream` scales the earnings in step 1. `ScaleContribution` scales the member's part of the `ContributionRequest` before step 2. The employer's share follows the scaled salary, and a match follows what the member pays (#50).
- `contribute` applies relief and limits to the scaled amounts with no event code.

**17. Downsizing.** *Expressible after C6.*
- Step 3: `SellProperty` calls `property_sale(ctx, sale)` for a `MainHome`. The pack returns no taxable gain (main-residence relief; the detail is in UK spec part 2). The secured debt is cleared from the proceeds, and the rest lands in cash.
- Step 7: `BuyProperty` debits the cash after the sale proceeds have landed.

**18. A second property sold at a gain.** *Expressible.*
- Step 3: `property_sale` returns `PropertyGain` for each owner by share, and it joins the period's `IncomeBreakdown`.
- Settle: `tax` taxes it (UK residential rates in spec part 2), and the tax is paid in settle.

**19. A milestone as an anchor.** *Expressible.*
- The stream ends at `Milestone { who, uk.state_pension_age }`, resolved by `resolve_timeline`.
- The State Pension entitlement stream from `prepare` starts in the same month. The pack test in §6.1 checks that they agree.

## 3. Findings from the UK rule spec, part 2 (S9–S14)

| Finding | Decision |
|---|---|
| **S9.** `GrowthRule` can't cap or floor growth on a Monte Carlo price path: DB indexation at prices up to 5% or 2.5%, DB revaluation in deferment, the triple lock | **Seam change C7.** `GrowthRule::Inflation { floor: Option<f64>, cap: Option<f64> }` (docs/07 §5.4). Each period's rate is that period's inflation from the price level, clamped. It is neutral, small, and the only way these streams can follow a path. The triple lock becomes prices with a 2.5% floor; earnings growth stays unmodelled. |
| **S10.** A DB commutation lump sum is capped by the allowance left on the path when it is paid | **Resolved by C4.** `characterise_entitlement_lump` runs in step 3 of the period in which the lump sum is paid, with that path's state. Any other entitlement amount that depends on state goes the same way. |
| **S11.** No hook sees a property purchase, so a Lifetime ISA first-home purchase can't get the exemption or the 20% rate | **Limitation at 1.0** (docs/07 §15.3). C6 moves the purchase into step 7, but the pack would still need a hook to see it, and the case is rare among people planning retirement. A Lifetime ISA withdrawal before 60 always bears the 25% charge. |
| **S12.** The survivor acquires inherited investments at market value; a property's single cost basis can't hold an inherited share and an own share | **Seam change C8**, for accounts: `Succession::Retitle` gains `cost_basis: Option<f64>`, and `MoveInto` adds the moved value to the target's balance and basis alike. **For property, a limitation:** the inherited share keeps the original basis, which overstates the gain on a later sale (§15.3). Most couples' only property is the main home, which is relieved anyway. |
| **S13.** Losses | **Seam change C9.** `IncomeParts` may carry a negative `RealisedGain` or `PropertyGain`, and nothing else may be negative. `tax` sets it against the same person's gains of the period. `end_period`, which now receives the period's settled income, records any unused loss in pack state, and later periods' `tax` reads it. Whether the UK pack carries losses forward at 1.0 is pack scope; the seam allows it. |
| **S14.** The annual allowance taper needs the whole year's income | **Resolved by C2,** with the income argument C9 adds. `end_period` tests the taper after settle with the full year's income. If 1.0 charges the excess (the UK spec lists the charge as not modelled), the effect records it and the next period's `tax` adds it as its own line; otherwise it is a warning. |

## 4. Verdicts

| Case | Verdict |
|---|---|
| 1 | Change C1 (S1) |
| 2 | Change C2 (S3) |
| 3 | Expressible |
| 4 | Change C1 (S5) |
| 5 | Change C4 |
| 6 | Change C5 (S6); case reworded |
| 7 | Change C3 |
| 8 | Expressible; milestone test amended |
| 9 | Change C3 (and C1 for trials) |
| 10 | Change C2 |
| 11 | Expressible |
| 12 | Expressible |
| 13 | Expressible |
| 14 | Change C6, and the UK conversion pair (S2) |
| 15 | Expressible |
| 16 | Expressible |
| 17 | Change C6 |
| 18 | Expressible |
| 19 | Expressible |

## 5. Decisions

Signed off by the lead on 2026-12-02 (PR #18), every recommendation accepted:
1. The walk-through and the seam changes C1–C9 are approved.
2. **Inherited pensions:** the UK pack models a beneficiary's drawdown account, tax-free when the member died before 75 and taxable from 75, never triggering the MPAA (answers uk.md §9 Q15).
3. **Tax-free cash on a date:** the UK conversion pair, DC pension or SIPP to cash (docs/07 §7.8).
4. **The MPAA trigger month:** the first month in the year in which the account is open and the owner has retired; a stated limitation.
5. **US required withdrawals in the first period:** taken, from a prior year-end balance the user enters or else the observation with a warning; the port-equivalence tests record the difference from eelozano.
6. **UK capital losses** are set against gains and carried forward at 1.0; an **annual allowance excess** raises a warning only.

docs/07 records these as §19 q19.

## 6. M2 seam changes

Found while building the thin slice (#34) and writing the US rule spec (#68). The Orchestrator proposed each in its issue, the lead approved them on 2026-12-03, and the M2 seam PR made them in code (R22). Each is additive except the removal of `ops::packs::later_years`.

| Issue | Problem found | Change |
|---|---|---|
| #55 | Nothing built a `FiguresTimeline` from a pack's built-in years and the user's overrides, so `ops` used only built-in years and `figures.edited` was always false. | A required **`FiguresSource::apply_overrides(built, changes) -> Result<(Figures, Vec<Warning>), Vec<Issue>>`**: only the pack knows its figures' shape. The core's **`figures_timeline(source, overrides)`** applies each year's changes, sets `edited` when a value differs from the built-in one, and refuses a change to a year with no built-in figures. A change made against another revision keeps the user's value with a warning (docs/07 §8.2). `ops` reads the user's files from `figures/<pack>-<year>.yaml` in the data root: the store decodes each with the household reader's guards, requires a `schema_version` no newer than its own, and hands the rest to the pack's `parse_overrides` as JSON text. |
| #56 | `FieldSpec` had no help or unit, though §11.3 asks for both; `FieldSet` can't be deserialized. | **`FieldSpec::help_key`** and **`unit_key`**, both `Option<&'static str>` English catalogue keys (R14). `FieldSet` stays as it is: `ops`' `FieldOut` is the wire shape by design and carries `help` and `unit`. |
| #57 | No seam said whether a pack indexes or holds its figures for later years, so `ops` kept a table by pack id. | **`FiguresSource::later_years() -> LaterYears { Indexed, Held }`**, `Indexed` by default; the flat pack holds. **`FiguresTimeline::later_years`** carries it to the engine and `ops`, and `ops::packs::later_years` is gone. |
| #69 (U10) | A contribution of whatever the law allows (eelozano's `FederalMaximum`, the UK's "pay in the annual allowance") had no rule: `contribute` can only lower a request. | **`ContributionRule::PackMaximum`** and a pure query, **`Rules::contribution_maximum(ctx, income, acct, months) -> Option<f64>`**, defaulting to `None`: the member's own maximum for the whole period, for the account and person, not counting employer money; the core prorates it by the share. The core adds the rule's share of it to the member's amount before the employer match, so events, pauses and the match apply as to any other rule; the share can sum above 1 (two rules, or a factor above 1). `contribute` still applies every limit and refuses any excess. `None` gives the `contribution.pack_maximum_unsupported` warning, and the rule pays nothing (R5). |
| #69 (U8) | A contribution can't be routed to another account. | No seam change at 1.0: the pack refuses what can't go where it was asked, with a warning (option c), listed as a limitation. Nothing in the core blocks a routing seam later. |

## 7. Later seam changes

Found while writing the UK and US packs' property, milestone and drawdown rules and the ops catalogue. The Orchestrator proposed each in its issue, the lead approved them on 2026-12-03, and one PR made them in code (R22). Each is additive.

| Issue | Problem found | Change |
|---|---|---|
| #104 | A property's `pack` had no schema, so every pack refused any fact on it; the main-residence reliefs (US §121, UK private residence relief) need facts about the home, such as the years lived in it. | **`Jurisdiction::property_schema() -> Vec<FieldSpec>`**, empty by default, declared and checked as an account kind's fields are. **`Property::pack`** is optional on disk and reads as empty when left out, so the household schema version doesn't change. The pack reads the facts in `validate` and `prepare`, those of a property a `BuyProperty` event creates too (`model::plan::bought_property_facts`), and the sale hook sees them on `PropertySale::pack`. `ops`' property edits take and return them, and `list_kinds` lists the schema as `property_fields`. The reliefs themselves are #109 (US) and #77 part 2 (UK). |
| #106 | A form, the CLI or an agent setting a drawdown phase or a conversion couldn't learn the pack's targets or conversion pairs without a prepared run, because only `Rules` gave them. | **`Jurisdiction::targets(tax_year) -> Vec<TargetSpec>`** and **`Jurisdiction::conversion_pairs(tax_year) -> Vec<ConversionSpec>`**, the types `Rules` already uses, empty by default and needing no plan. Each pack's `Rules` builds its lists from the same functions as these methods, even where a function returns an empty list today, so a pack that adds targets fills one place; a test per pack checks the two agree for a sample household. `ops` adds `list_targets {pack, tax_year?}` and `list_conversion_pairs {pack, tax_year?}` (docs/07 §9.2), which need no household; without a plan the lists are the pack's defaults, which a plan may change (a US target is a person's by default and the household's under married filing jointly), and given `household` and `scenario` they are that scenario's prepared rules' own. |
| #102 | A milestone's label was a finished English string with its date written in (uk.md §18), so it couldn't be translated once for every date, and the date couldn't be shown in the user's format. | **`Label { key, args: BTreeMap<String, LabelArg> }`**, with **`LabelArg`** `Date(Date) \| Money(f64) \| Number(f64) \| Text(String)`, on `Milestone` and `MilestoneChange`. The key is the English catalogue string with named placeholders such as `{date}` (R14). The interface formats each argument for the locale; `ops` returns a label as `{key, args, text}`, `text` being the English rendering with ISO dates. The UK pack's dated labels carry their dates and ages as arguments; the US pack's labels have none. `LabelArg::Date` holds the core's `Date`, not `chrono::NaiveDate` as first decided, because `cargo deny` refuses `chrono` as a direct dependency (correction recorded on #102). |
