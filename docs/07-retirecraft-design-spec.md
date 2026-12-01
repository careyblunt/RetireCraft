# 07 — RetireCraft design specification

> **Status: draft 1, 2026-12-01.** This follows doc 06 (the assessment). Doc 06 is a private working note kept in the gitignored `plan/` folder, so references to it below won't resolve in the public repository. This document records the decisions taken on 2026-12-01:
> - **Engine: hybrid.** A new jurisdiction-neutral core. It ports the neutral parts of `eelozano/retirement` (MIT, attributed). The US rules are ported into a US pack. The UK pack is new, written from HMRC, DWP and gov.uk publications.
> - **Launcher status: community app.** RetireCraft lives in its own repository, with its own publisher identity and updater, as CashCraft does. Identity is kept in one place so that a later move to official status is a configuration change (§13.3).
> - **Launch: US and UK together, core first.** The two country packs are built in parallel, and 1.0 ships when both pass their rule tests.
>
> **Sources read:**
> - doc 06;
> - `eelozano/retirement` at `9fa123d` (engine code and `docs/ARCHITECTURE.md`);
> - CashCraft 0.3.0 (`AGENTS.md`, `docs/mcp.md`, `docs/updates.md`, `docs/artcraft-launcher.md`, `crates/engine/src/{ops,i18n,money}.rs`);
> - storytold `craft-contrib` standards and RFCs 0015, 0017, 0018 and 0072;
> - `craft-launcher` catalog and platform code;
> - the `craft-libs` crate READMEs (all read 2026-12-01).
>
> **Audience:** the project lead, and the agents who will build RetireCraft (§16). A rule written as **MUST** here is binding on every task brief.

---

## Contents
1. Product
2. Principles
3. Craft compliance
4. Architecture
5. Data model
6. The jurisdiction interface
7. Simulation
8. Storage and files
9. Operations, command line and MCP
10. CashCraft integration
11. Interface
12. Internationalisation
13. Packaging, updates and the launcher
14. Testing
15. Regulation, privacy and honesty
16. Multi-agent development
17. Milestones
18. Risks
19. Open questions
- Appendix A: eelozano porting map
- Appendix B: US pack rule checklist
- Appendix C: UK pack rule checklist
- Appendix D: Task brief template

---

## 1. Product

### 1.1 What it is
RetireCraft is a desktop retirement planner that runs entirely on the user's computer. It projects a household's finances from today to the end of life. It shows the uncertainty in that projection, and it lets people compare decisions side by side, for example:
- when to retire;
- when to take a state pension;
- how much to spend;
- which accounts to draw from first.

It is a Craft app: pure Rust and egui. Every feature can be reached from a command line (`retirecraft-cli`) and an MCP server (`retirecraft-cli mcp`).

### 1.2 Who it is for
- Households in the **United States** and the **United Kingdom** who plan for themselves. Other countries follow through new jurisdiction packs.
- People who would otherwise pay a yearly subscription to a web planner and hand it their most sensitive long-range data.
- People who use CashCraft for their day-to-day finances and want their plan to start from real balances.

### 1.3 What it is not
- **Not advice.** It projects the consequences of the choices the user enters. It never recommends a product, a provider or a course of action (§15).
- **Not for advisers.** It has no client management, compliance records or suitability reports.
- **Not a ledger.** It does not record transactions. CashCraft does that, and RetireCraft reads from it (§10).
- **Not a market-data tool.** It fetches no prices and no rates from the network. The only network call is the optional update check.

### 1.4 Capabilities at 1.0

| Area | 1.0 |
|---|---|
| Projection | Deterministic year-by-year projection to the last death. Real (today's money) and nominal views. Cash flow, balances, tax and net worth by tax year. |
| Uncertainty | Monte Carlo: seeded, parallel and reproducible, giving a probability of success, percentile fans and failure-timing diagnostics. Historical back-testing is built in as a mechanism, and ships with data only once a licence is settled (§7.5). |
| Income | Earnings, state pensions (US Social Security; UK State Pension), defined-benefit pensions, annuities and other dated income streams. |
| Wrappers | Each country's tax wrappers, through its pack. Contributions with limits and employer contributions. Withdrawals with access ages, penalties and required withdrawals. |
| Tax | Income tax by band, with the marginal rate and the next threshold. Capital gains. Pension tax-free amounts. Each figure is shown with its tax year and its source. |
| Withdrawal strategy | Order of drawdown, phased policies, and filling a tax band or allowance to a target. |
| Scenarios | Several per household, compared side by side, with what-if sliders. |
| Life events | Retirement dates, deaths and survivors, one-time inflows and outflows. |
| Import | Balances from CashCraft. Households from eelozano/retirement YAML (US). |
| Export | CSV of the projection, and a printable report. |
| Languages | English (en-US and en-GB vocabulary). The translation system is ready from day one. |

Deferred to later versions (§17.2): liabilities and property as their own containers, inheritance and estate tax, conversion and allowance-filling explorers, more countries, encryption at rest, and mobile.

---

## 2. Principles

1. **Engine is a pure function.** `simulate(plan, pack, figures, returns, path) -> Projection`. It does no I/O and has no global state, so Monte Carlo is simply many calls.
2. **The core knows no country.** No US or UK term, rule, age or figure appears in `retirecraft-core`. A test enforces this with a scan for forbidden identifiers such as `401`, `ira`, `roth`, `isa`, `sipp` and `social_security` (§14.6).
3. **Facts and decisions are separate.**
   - The household holds facts: people, balances, entitlements.
   - Each scenario holds decisions.
   - Imports only ever change facts.
4. **Yearly law is data, not code.** Tax figures come from versioned, editable files, each tagged with its tax year and its source. A release never overwrites a user's edited figures.
5. **A release never silently changes a saved plan's results.** The engine version is stored with each projection. A change to the numbers is announced in the release notes, and tested by golden files (§14.3).
6. **Honest output.** Results come with their assumptions, their warnings and the age of the data behind them. Unsupported cases are named, never projected as if supported (rule 15).
7. **Every feature is a command.** The GUI, CLI and MCP all call the same operations (§9).
8. **Money is `f64` in projections and is rounded once, at boundaries:** import, display and export. This follows eelozano decision 9: this is projection maths, not accounting.

---

## 3. Craft compliance

How RetireCraft meets each Craft rule that applies to it. "Rule n" refers to `craft-contrib/standards/app-agents.md`.

| Rule or standard | How RetireCraft meets it |
|---|---|
| 11: Rust only, no webview | egui through `craft-ui`. No JS, TS, Tauri or webview. The eelozano React front end is not ported. |
| 9, 10: shared code in craft-libs; git dependencies only from storytold, at one `rev` | `craft-*` crates are pinned at one `rev`. The money formatter (§12.4) and chart widgets (§11.4) are written so they can be proposed to craft-libs. |
| 12: dates with `chrono` | `YearMonth` is a thin type over a month index. Conversions to and from calendar dates go through `chrono`. |
| 13: lint, no panics, `unsafe` | Workspace lints as in CashCraft: `unsafe_code = "forbid"`, and `unwrap_used`, `expect_used`, `panic`, `todo`, `unreachable` and `unimplemented` denied. No `allow` attributes. |
| 14: panels act through commands; theme tokens; headless | Every edit is an `ops` call (§9.1). Colours come from `craft-theme` tokens. Every feature has a CLI and MCP path. Each `docs/gaps.d/` entry has a `headless:` field (RFC-0052). |
| 15: no fake success | Unsupported cases raise a `Warning` with a stable code (§7.6). Placeholders are refused, not drawn. |
| 16: i18n | `craft-i18n`, with English text as the key (§12). |
| 17: CI through craft-common-actions | `ci.yml` and `release.yml` call the shared actions where they exist. |
| 18: MCP roots | `retirecraft-cli mcp` refuses to start without `--automation-read-root` and `--automation-write-root`. It uses `craft-mcp::roots::Roots` (§9.4). |
| 19: progress fragments | `docs/progress.d/<issue>-<slug>.md` (RFC-0017). |
| 20: secrets and personal data | No real people in fixtures. Demo households are invented. No telemetry. |
| 21: accessibility | Keyboard-only use, an accessibility tree for every chart (§11.5), contrast checked through theme tokens. |
| 22, naming | "RetireCraft" must be checked against `naming.md` before first release (§19). Feature names are our own, with none taken from other planners. |
| 23–24, clean room | eelozano is MIT and may be read and ported (Appendix A). Other planners may be studied only from their public documentation, by an Observer (§16.2). No GPL, LGPL or AGPL source is read. Every asset gets an `ATTRIBUTION.md` row. |
| Project licence | **MIT** (`LICENSE`; `license = "MIT"` in `[workspace.package]`). No Craft standard sets an app's own licence. Most Craft projects are MIT OR Apache-2.0, and MIT is compatible with that. Code taken in under MIT OR Apache-2.0 (craft-libs, CashCraft's updater) is used under its MIT option, with its notices kept. A crate offered to craft-libs (`retirecraft-money`, `retirecraft-charts`) is relicensed MIT OR Apache-2.0 at that point, which the project can do because it owns that code. |
| 26, licences | `deny.toml` holds the Craft allowlist (CashCraft's list plus `CC-BY-4.0`, `CC-BY-SA-4.0`, `CDLA-Permissive-2.0` and `LicenseRef-Public-Domain` if needed). `cargo deny check` runs in CI. |
| 27–32, tests | One integration test binary per crate (`tests/it/main.rs`). Tests assert relations, not chosen values. Hostile-input sweeps use `craft-testkit` (§14). |
| RFC-0018, CLI | `retirecraft-cli` follows it in full (§9.3). |
| RFC-0015, confinement | §9.4. |
| RFC-0072, `AGENTS.md` | The shared rules plus a `## This repository` section (§16.6). |

---

## 4. Architecture

### 4.1 Workspace layout

```
retirecraft/
  Cargo.toml                 workspace; version only here; lints; craft-libs at one rev
  AGENTS.md  CLAUDE.md  ATTRIBUTION.md  NOTICE  LICENSE (MIT)  SECURITY.md
  deny.toml  rustfmt.toml  clippy.toml  rust-toolchain.toml
  crates/
    core/          retirecraft-core      model, period grid, pipeline, solvers, Monte Carlo, traits
    juris-us/      retirecraft-us        US pack: kinds, rules, tax, Social Security, figures
    juris-uk/      retirecraft-uk        UK pack: kinds, rules, tax, State Pension, figures
    juris-test/    retirecraft-flat      test-only pack: flat tax, no state pension, no limits
    money/         retirecraft-money     Currency, Money formatting and parsing per Region
    store/         retirecraft-store     data root, household files, figures files, snapshots
    ops/           retirecraft-ops       every operation, JSON in and out; tool definitions
    cashcraft/     retirecraft-cashcraft read-only CashCraft import (process and file modes)
    charts/        retirecraft-charts    fan, stacked area, bar, band and flow widgets on egui
    ui-egui/       retirecraft-ui        panels, view models, screenshot mode
    update/        retirecraft-update    adapted from CashCraft's updater (§13.2)
    icon/          retirecraft-icon      icon scaling (xtask icons)
  apps/
    retirecraft/       desktop shell (eframe through craft-ui shell)
    retirecraft-cli/   CLI and MCP server
  xtask/            cargo xtask ci | icons | assets | version | figures-check
  packaging/        windows (MSI), macos (DMG), linux (AppImage, tar.gz, deb, rpm)
  fixtures/         invented demo households; golden projections
  i18n/             English catalogue extract; translations if not hosted in storytold/craft-i18n (§12.6)
  docs/             these documents; rules/ (cited rule specs); progress.d/; gaps.d/
```

### 4.2 Dependency direction

```
            retirecraft-core  <──  retirecraft-money (no deps on core)
              ^    ^    ^
     ┌────────┘    │    └─────────┐
 retirecraft-us  retirecraft-uk  retirecraft-flat
     ^               ^
     └──── retirecraft-store ─────┘ (knows the pack registry for validation)
                  ^
          retirecraft-ops  <── retirecraft-cashcraft
           ^           ^
 retirecraft-ui     retirecraft-cli (CLI + MCP)
   ^   (uses retirecraft-charts)
 apps/retirecraft
```

Rules:
- `core` depends on nothing of ours. A pack depends only on `core`.
- `ops` is the only crate that knows every pack. It holds the **pack registry**, a `fn packs() -> &[&dyn Jurisdiction]`.
- `ui` and `cli` never call `core` or a pack directly. They go through `ops`, except for read-only view models built from an `ops` result.
- `charts` depends on egui and `craft-theme` only, so it can move to craft-libs unchanged.

### 4.3 External dependencies (planned)

| Crate | Use | Licence |
|---|---|---|
| `craft` facade: `craft-ui`, `craft-theme`, `craft-i18n`, `craft-settings`, `craft-atomic`, `craft-quit`, `craft-dialogs`, `craft-mcp`, `craft-mcp-server`, `craft-table`, `craft-automation`, `craft-testkit`, `craft-xtask` | Platform | MIT OR Apache-2.0 |
| egui and eframe through the storytold fork that craft-libs pins | GUI | MIT OR Apache-2.0 |
| serde, serde_json | Model and operations | MIT OR Apache-2.0 |
| serde_yaml_ng | Household and figures files | MIT |
| rand, rand_distr | Monte Carlo | MIT OR Apache-2.0 |
| rayon | Parallel paths | MIT OR Apache-2.0 |
| chrono | Calendar | MIT OR Apache-2.0 |
| clap (+ clap_complete, clap_mangen), thiserror | CLI (RFC-0018) | MIT OR Apache-2.0 |
| ureq + rustls + ring, rustls-native-certs | Update check (as CashCraft) | ISC, MIT, Apache-2.0 |

`ts-rs` (from eelozano) is **not** used.

Each addition gets an `ATTRIBUTION.md` row in the same PR.

---

## 5. Data model

The names below are the `retirecraft-core` types. Packs add their own typed data through `PackData` (§5.6).

### 5.1 Time
- **`YearMonth { year: i32, month: u8 }`**, ported from eelozano. The model has no day-level dates. A date a user types, or one imported from CashCraft, becomes its month.
- **`FiscalYear { start_month: u8 }`** is supplied by the pack: 1 for the US, 4 for the UK.
  - The UK tax year starts on 6 April. At month resolution it is modelled as starting in April, and the 1–5 April overlap is ignored. This approximation is documented in the UK rule spec and in the interface (§15.3).
- **Period grid.** Each period is one fiscal year of the household's pack.
  - Period 0 is a stub, from the plan's start month to the month before the next fiscal-year start.
  - The last period ends at the end of the fiscal year in which the last person dies.
  - This replaces eelozano's calendar-year grid (doc 06 §6.1; ARCHITECTURE §4) and is the main structural change to the ported code.
- **`TaxYearLabel`** comes from the pack: "2026" in the US, "2026/27" in the UK, made translatable through the pack.

### 5.2 Household (facts)

```rust
pub struct Household {
    pub schema_version: u32,
    pub id: HouseholdId,
    pub name: String,
    pub sample: bool,                 // demo data: always labelled in the interface
    pub jurisdiction: JurisRef,       // { pack: "uk", region: Some("sct") } — sub-national rules
    pub currency: Currency,           // ISO 4217; one currency per household at 1.0
    pub as_of: YearMonth,             // the month the balances describe
    pub people: Vec<Person>,          // one or two at 1.0
    pub accounts: Vec<Account>,
    pub entitlements: Vec<Entitlement>, // state pensions, DB pensions: facts about rights
    pub sources: Vec<SourceLink>,     // where facts came from (CashCraft mapping, §10)
    pub scenarios: Vec<Scenario>,
}

pub struct Person { id, name, birth: YearMonth }

pub struct Account {
    pub id: AccountId,
    pub owner: PersonId,              // every account has one owner (eelozano decision 8)
    pub name: String,
    pub kind: KindId,                 // pack-namespaced: "us.trad_401k", "uk.sipp", "uk.isa"
    pub role: Role,                   // derived from kind by the pack; stored for readability
    pub allocation: AllocationRef,    // risk tier or fixed rate (ported)
    pub observations: Vec<Observation>, // { as_of, balance, cost_basis: Option<f64>, source }
    pub pack: PackData,               // kind-specific facts, validated by the pack
}

pub enum Role { PreTaxPension, TaxFreeWrapper, Taxable, Cash, HealthWrapper, Other }
```

`Role` is how the core reasons generically. It drives:
- default drawdown order;
- whether the account has a cost basis;
- whether interest or dividends are taxed while the money stays in the account.

The pack decides everything that depends on the law.

### 5.3 Scenario (decisions)

```rust
pub struct Scenario {
    pub id: ScenarioId,
    pub name: String,
    pub people: BTreeMap<PersonId, PersonPolicy>,      // retirement month, life expectancy age
    pub accounts: BTreeMap<AccountId, AccountPolicy>,  // contributions, one-time, employer
    pub entitlements: BTreeMap<EntitlementId, EntitlementPolicy>, // claiming/deferral, lump-sum choice
    pub streams: Vec<CashFlowStream>,                  // ported, with StreamBoundary
    pub assumptions: Assumptions,                      // inflation, returns, volatility, survivor factor
    pub drawdown: DrawdownPolicy,                      // ported phased waterfall
    pub pack: PackData,                                // pack-specific decisions
    pub display: DisplayPrefs,                         // real/nominal
}
```

`compose(household, scenario) -> Plan` and `decompose`, ported from eelozano, keep the split exhaustive: a new field doesn't compile until it has been assigned to one side.

### 5.4 Streams and boundaries
Ported unchanged from eelozano:
- `CashFlowStream { direction, annual_amount, start, end, growth, survivor_percentage, kind }`
- `StreamBoundary` with the variants `PlanStart`, `PlanEnd`, `Date`, `AtRetirement`, `AtDeath` and `AtAge`.
- `GrowthRule` with the variants `Inflation`, `Fixed` and `None`.

The `Pension` stream kind becomes a generic `DefinedBenefit`, with an indexation rule and a survivor percentage.

### 5.5 Entitlements
An **entitlement** is a right to future income whose amount the pack works out. Examples:
- US Social Security: the benefit at full retirement age (PIA).
- UK State Pension: the forecast weekly amount, or the qualifying years.
- A defined-benefit scheme.

The household holds what the person is entitled to. The scenario holds when and how they take it (claiming age, deferral, commutation). At simulate time the pack turns each entitlement into ordinary streams. This generalises eelozano's "Social Security is the first-class exception" (decision 10).

### 5.6 `PackData`
Holds pack-specific facts and decisions with no change to the core schema.
- It is stored as a serde value. The pack parses it into its own typed struct, for example `UkAccountFacts { lump_sum_taken: f64, crystallised: f64, ... }`.
- A pack MUST reject unknown fields and report each problem with a path. It never ignores one.
- The pack declares a schema (`KindSpec`) for each account kind, listing fields, types, ranges and translatable labels. The interface builds its forms from it, so a new country needs no UI code for its account kinds (§11.3).

### 5.7 Deferred containers (post-1.0, designed now)
These are eelozano ARCHITECTURE §7, points 1 and 2.
- **`Property`**: illiquid and outside drawdown. It has a value, a growth rate and an optional sale event that turns into a one-time inflow.
- **`Liability`**: a balance, a rate and a payment schedule. Its payments become expense streams.
- **Net worth** becomes the sum of accounts plus property minus liabilities.

The `Projection` already carries `property` and `liabilities` columns, always zero at 1.0, so that adding them later changes no output type.

---

## 6. The jurisdiction interface

### 6.1 Traits

```rust
/// A country (or a set of rules) RetireCraft can plan for. One static instance per pack.
pub trait Jurisdiction: Send + Sync {
    fn id(&self) -> &'static str;                       // "us", "uk"
    fn regions(&self) -> &[RegionSpec];                 // US states; UK: "eng"/"wls"/"nir"/"sct"
    fn fiscal_year(&self) -> FiscalYear;
    fn tax_year_label(&self, start_year: i32) -> String;
    fn kinds(&self) -> &[KindSpec];                     // account kinds and their fields
    fn entitlement_kinds(&self) -> &[EntitlementSpec];
    fn figures(&self) -> &dyn FiguresSource;            // built-in years + parsing user files
    fn validate(&self, plan: &Plan, figs: &Figures) -> Vec<Issue>;
    /// Resolves everything that is fixed for a whole run (ages, dates, entitlement streams).
    fn prepare(&self, plan: &Plan, figs: &Figures, prices: &PriceLevel)
        -> Result<Box<dyn Rules>, Vec<Issue>>;
}

/// The compiled rules for one plan; called by the core's period pipeline.
pub trait Rules: Send + Sync {
    fn entitlement_streams(&self) -> Vec<CashFlowStream>;
    fn contribute(&self, ctx: &PeriodCtx, req: &[ContributionRequest]) -> Vec<ContributionResult>; // limits, relief, employer
    fn required_withdrawals(&self, ctx: &PeriodCtx, accts: &[AccountView]) -> Vec<(AccountId, f64)>;
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access; // Open | Penalised{rate} | Closed
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts;      // how a withdrawal is taxed
    fn characterise_growth(&self, ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts; // interest, dividends
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult;
    fn on_death(&self, ctx: &PeriodCtx, who: PersonId) -> SurvivorChanges; // filing status, transfers, inherited wrappers
    fn targets(&self) -> &[TargetSpec];   // bands/allowances a drawdown phase may fill (§7.4)
}
```

### 6.2 Income and tax types

```rust
pub enum Character {               // what a pound or dollar of income *is*; the pack decides tax
    Earnings, StatePension, DefinedBenefit, PensionTaxable, PensionTaxFree,
    Interest, Dividends, RealisedGain, TaxFree, Other(&'static str),
}
pub struct IncomeBreakdown { pub by_person: BTreeMap<PersonId, BTreeMap<Character, f64>> }

pub struct TaxResult {
    pub total: f64,
    pub lines: Vec<TaxLine>,        // { label_key, person, base, amount } — for the tax-year inspector
    pub marginal_rate: f64,         // on the next unit of PensionTaxable income
    pub next_threshold: Option<f64>,// how much more income before the marginal rate changes
}
```

Two changes from eelozano:
- `TaxResult` is wider than `{ tax }`. This addresses ARCHITECTURE §7.4: the UK's allowance-filling logic and the US's bracket-filling logic both need the marginal rate and the next threshold.
- Income is held per person, because UK income tax is assessed on each individual, while US joint filing adds the two people together inside the pack.

### 6.3 Cliffs and tapers
The gross-up solver assumes tax rises continuously with income (ARCHITECTURE §7.3). Rules with cliffs break that:
- the US IRMAA surcharge and ACA subsidy;
- the UK personal allowance taper. A taper is continuous, but its marginal rate is steep.

The policy:
- the solver uses bisection on `tax()`, which tolerates tapers;
- a pack reports any true cliff as a `Warning` with the amount by which income came within or crossed it, and does not try to optimise around it at 1.0.

### 6.4 Figures

```rust
pub trait FiguresSource {
    fn built_in_years(&self) -> &[i32];
    fn built_in(&self, tax_year: i32) -> Option<Figures>;
    fn parse(&self, text: &str) -> Result<Figures, Vec<Issue>>; // a user's file
}
pub struct Figures { pub pack: &'static str, pub tax_year: i32, pub sources: Vec<Citation>, pub data: PackData }
```

- Built-in figures for each tax year are frozen functions, as in eelozano (`tax_year_2026()`). A new year adds a function and never edits an old one.
- **Indexing past the last known year.** Figures for later years are indexed from the last known year by the scenario's price level and rounded down to the statutory step (ported `index_to`).
  - A pack may mark a figure **frozen**: not indexed, held flat in cash terms by law. UK thresholds frozen by statute are an example.
  - A frozen figure carries the year until which the freeze is legislated, after which an assumption chosen in the scenario applies.
- **Every figure carries a citation:** document, section and date read. The interface shows the tax year and source of the figures in use on every result screen.

### 6.5 The flat test pack
`retirecraft-flat` has:
- a flat tax rate;
- no limits;
- no access ages;
- one generic kind for each role.

It exists so that the core's tests and the hand-computed micro cases (§14.2) have no country in them, and so that agents can build the core before either real pack exists. It is never shown to users.

---

## 7. Simulation

### 7.1 Pipeline
For each period, the core runs these steps in order. The pack hooks named in brackets come from §6.1.

1. **Streams.** Accrue income and expenses in proportion to the overlap with the period (ported `overlap_fraction`). Entitlement streams come from `prepare`.
2. **Contributions.** The pack applies limits, tax relief and the employer's share (`contribute`).
3. **One-time** inflows and outflows.
4. **Required withdrawals** (`required_withdrawals`).
5. **Interest and dividends** (`characterise_growth`).
6. **Access.** Mark each account open, penalised or closed (`access`).
7. **Settle.**
   1. Work out the base tax (`tax`).
   2. If there's a surplus, reinvest it.
   3. Otherwise withdraw what's needed, grossed up for tax, using the drawdown policy and the ported solver. Each withdrawal is taxed through `characterise`.
8. **Grow** the balances by the period's returns.
9. **Snapshot.**

### 7.2 Ported unchanged (apart from the fiscal-year grid)
- The run context and per-period state (`RunContext`, `RunState`, `PeriodContext`, `PeriodState`).
- `compound` and `growth_factor`.
- `PriceLevel` (`Constant` or `Path`), with nominal figures plus deflators (decision 3).
- The `solve` / `gross_up` fixed-point solver, with its bisection fallback.
- The phased drawdown waterfall (`strategies/phased.rs`, with its US parts removed).
- The survivor pension continuation and the expense step-down.

### 7.3 Projection

```rust
pub struct Projection {
    pub engine_version: &'static str,
    pub pack: &'static str, pub figures_year: i32, pub figures_edited: bool,
    pub periods: Vec<PeriodSnapshot>,   // ported fields + tax_lines + marginal_rate + property/liabilities (0)
    pub warnings: Vec<Warning>,
    pub streams: Vec<StreamInfo>, pub one_time: Vec<OneTimeInfo>,
}
```

### 7.4 Drawdown policy
The ported phases and stack entries carry two changes:
- **`PhaseStart`** loses its US variant (`PenaltyFree`) and gains a general `AccessOpens(KindId)`, which works out the date from the pack's `access` rule.
- **`PhaseRule::FillTarget(TargetId)`** replaces the US-only `MagiTarget`.
  - The pack lists its targets (`targets()`). Examples: US, "top of the 12% bracket" and "ACA MAGI ceiling"; UK, "personal allowance", "top of the basic-rate band" and "tax-free lump sum only".
  - The phase draws pension income until it reaches the chosen target.
  - This is a policy the user chooses. RetireCraft compares outcomes and never ranks or recommends a policy (§15.1).

### 7.5 Returns, Monte Carlo and history
- **Return models**, ported:
  - `FixedReturns`.
  - `StochasticReturns`: stateless, seeded per (seed, path, period) through SplitMix64.
  - `HistoricalReturns`.
- **Changes to the ported return model:**
  - the seed becomes `u64`, since the TypeScript constraint is gone;
  - a `LogNormal` option is added beside the ported arithmetic-normal one, and is the default for new plans. Ported plans keep `Normal`.
  - a correlation between asset tiers is a post-1.0 extension: the trait is unchanged, and the tiers stay perfectly correlated at 1.0.
- **Monte Carlo.** The ported rayon loop keeps paths in order, so results are identical bit for bit whatever the thread count; a test checks this (§14). It reports progress and can be cancelled (`RunControl`). The default is 1,000 paths and the cap is 10,000.
- **History.** The back-test mechanism is ported. **No historical data ships at 1.0** (doc 06 §4.3), for these reasons:
  - Shiller's series has no licence that can be shown.
  - The Open Government Licence v3.0 (used for ONS data) is not on the allowlist.
  - Users may load their own CSV file from the read root, or through a file dialog. It is validated, and its source is shown on every back-test result.
  - An RFC to settle open data sources (CPI from the BLS is public domain) runs in parallel (§19).

### 7.6 Warnings
`Warning { code: &'static str, period, person, account, data }` carries a stable code, for example `depleted`, `required_withdrawal_unallocated`, `access_penalty_paid`, `cliff_crossed` or `figures_indexed_past_known`.
- The code is how CLI and MCP output identifies a warning.
- The interface translates it through the catalogue.
- A pack prefixes its own codes (`uk.mpaa_triggered`).

---

## 8. Storage and files

### 8.1 Data root
| Platform | Default |
|---|---|
| Windows | `%USERPROFILE%\Documents\RetireCraft` |
| macOS | `~/Documents/RetireCraft` |
| Linux | `$XDG_DOCUMENTS_DIR/RetireCraft` |

`RETIRECRAFT_DATA_DIR` or `--data-dir` overrides the default. Application settings (language, region, theme, updates, the last household opened) go through `craft-settings` (`config.toml`), not into the data root.

```
RetireCraft/
  households/<id>.yaml   (+ .bak)
  figures/<pack>-<year>.yaml           user-editable; written from the built-in only if missing
  .history/<id>/<timestamp>.yaml       last 20 pre-edit snapshots per household
  .imports/<id>/<yyyy-mm>.yaml         balances as imported, never pruned (audit of facts)
  .trash/
```

### 8.2 Rules
- **Atomic writes** through `craft-atomic`: write a temporary file, copy the old one to `.bak`, then rename. `craft-quit` guards closing with unsaved changes.
- **`schema_version`** in every file.
  - An older file is migrated on read and written back only after the user changes it.
  - A file from a newer version is refused and never rewritten (the CashCraft rule).
  - Each migration comes with a test that opens a file of the old version.
- **Hostile input.** The YAML is read with size and depth caps. Errors carry the file path and the YAML path. No input panics (§14.5).
- **Readable format.** YAML with explicit tags, which a person can diff. Floats are written with `ryu` shortest round-trip, so saving a file twice gives the same bytes.
- **Locks.** One process writes a household at a time, using a `.lock` file holding the process id. Other readers can still read.

### 8.3 Importing eelozano households
`import_eelozano` reads an eelozano `HouseholdFile` (schema v2). It maps each US account kind and plan type to a `us.*` kind, and Social Security to a `us.social_security` entitlement. It reports anything it cannot map. This gives a direct way in for eelozano users, and doubles as a cross-check, since the same plan should project the same way (§14.3).

---

## 9. Operations, command line and MCP

### 9.1 `retirecraft-ops`
- One registry of operations, each `fn(&mut Session, Value) -> Result<Value, OpError>` with a JSON schema. This is CashCraft's `ops.rs` pattern.
- The GUI's panels call the same operations (rule 14). The GUI holds one `Session` (the open household and caches) and sends commands. Undo and redo work on these commands.
- `OpError` is a `thiserror` enum with a stable code and English text for the CLI and MCP. The GUI translates it by code.
- **Amounts** come out as numbers rounded to the currency's minor unit, with the currency code beside them. In output, `"real": true` means in today's money; `false` means nominal.

### 9.2 Catalogue at 1.0

| Group | Operations |
|---|---|
| Households | `list_households`, `get_household`, `create_household`, `create_sample`, `rename_household`, `duplicate_household`, `delete_household` (moved to trash), `list_snapshots`, `restore_snapshot` |
| People | `add_person`, `update_person`, `remove_person` |
| Accounts | `list_kinds` (from the pack, with field schema), `add_account`, `update_account`, `remove_account`, `record_balance` (one observation), `list_balances` |
| Entitlements | `add_entitlement`, `update_entitlement`, `remove_entitlement` |
| Scenarios | `list_scenarios`, `create_scenario`, `clone_scenario`, `rename_scenario`, `delete_scenario`, `set_policy` (person, account or entitlement policy), `add_stream`, `update_stream`, `remove_stream`, `set_assumptions`, `set_drawdown`, `list_targets` |
| Projection | `project` (summary and per-period table, real or nominal), `explain_year` (tax lines, withdrawals, warnings for one tax year), `monte_carlo` (rate, percentiles, diagnostics; `paths` and `seed`), `backtest` (needs a history file), `compare` (several scenarios, key results side by side), `what_if` (a projection with temporary overrides, nothing saved) |
| Figures | `list_figures` (built-in and user, with year, source and edited flag), `get_figures`, `check_figures` (validate a user file), `reset_figures` |
| Import | `cashcraft_preview`, `cashcraft_apply` (§10), `import_eelozano`, `import_history` (a returns CSV) |
| Export | `export_csv` (projection table), `export_report` (printable HTML or PDF; PDF after 1.0), `export_household` (copy the YAML file) |
| App | `about` (version, engine version, packs, figure years), `updates` (check only) |

### 9.3 `retirecraft-cli` (RFC-0018)
- Subcommands mirror the groups above, for example `retirecraft-cli project --household "Ours" --scenario "Retire at 60" --real`, `retirecraft-cli scenario clone …` and `retirecraft-cli figures check file.yaml`.
- `retirecraft-cli call <op> --args '<json>'` runs any operation, for scripts.
- `retirecraft-cli tools` lists the operations and their schemas.
- Exit codes are 0, 1, 2 and 128+signal. Results go to stdout, and `--json` prints JSON only. Errors go to stderr as `error: …`.
- Paths are read as `OsString`, and `std::env::args` is banned. `main` calls `run(args, out, err)`, which the tests call too.
- Environment variables (`RETIRECRAFT_DATA_DIR`, `RETIRECRAFT_LANG`, `RETIRECRAFT_HOUSEHOLD`) are declared with clap `env =`, and a flag wins over its variable. A variable never grants access to files or the network.
- Completions and man pages are generated by `clap_complete` and `clap_mangen` and installed by the Linux packages.
- Tables are printed in the user's language and region. `--json` and MCP output is always English with machine number formats.

### 9.4 MCP server
- `retirecraft-cli mcp --automation-read-root <dir> --automation-write-root <dir>`. Each flag can be repeated, and the server refuses to start without both. It is built on `craft-mcp-server` (stdio JSON-RPC) and `craft-mcp::roots::Roots`.
- **Paths.** Read access covers imports (eelozano YAML, history CSV, a CashCraft JSON export); write access covers exports. Every path is resolved first (symlinks, `..`, junctions, UNC paths) and then checked. Hard links are refused. A refusal names the path, the kind of access and the roots.
- **The data root** is chosen by whoever starts the server (`--data-dir`) and is not an agent path. Household operations work by id or name, not by path.
- **Confined means no child processes** (RFC-0015). So, in MCP mode, CashCraft balances come in one of two ways (§10.3):
  - the agent reads them from CashCraft's own MCP server and passes them to `cashcraft_apply`;
  - the agent points at a JSON export in the read root.
- **The shared RFC-0015 escape-test table** runs in CI.
- **Advice guard.** Every MCP tool description that returns results carries the same sentence: "Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions." `compare` returns differences, never a "best" scenario.
- **Destructive operations** (`delete_*`, `restore_snapshot`, `reset_figures`, `cashcraft_apply` without a preview token) require `confirm: true`. The description says to ask the user first. This is CashCraft's preview-then-apply token pattern.
- **Language.** The MCP server is in English whatever the app's language (CashCraft convention).

---

## 10. CashCraft integration

### 10.1 Scope
- Read-only, one way: CashCraft → RetireCraft.
- Only facts come across: account balances and their date, valuations of investment accounts, and optionally the net-worth history to show alongside the plan.
- Nothing is ever written to CashCraft.
- RetireCraft never opens CashCraft's data file. CashCraft's rule is that its file is used only through its own store protocol.

### 10.2 What is read
These are the CashCraft operations used, all of which exist in 0.3.0:

| Need | CashCraft operation | CLI |
|---|---|---|
| Accounts with their kind, currency and current balance | `list_accounts` | `cashcraft-cli accounts list --json` |
| Investment value, amount invested, gain | `list_valuations` | `cashcraft-cli accounts values --json` |
| Balance history (optional chart) | `account_history`, `net_worth` | as listed in `cashcraft-cli tools` |

CashCraft's account kinds are `bank`, `cash`, `credit_card`, `savings`, `investment` and `loan`. None of them says "pension" or "ISA", so the user maps each CashCraft account once to a RetireCraft account, or to "ignore". The mapping is kept in the household's `sources`. When a new account appears in CashCraft, the user is asked about it.

### 10.3 Modes
1. **Desktop and CLI:** RetireCraft runs `cashcraft-cli … --json` as a child process. It finds the program through the launcher's install paths or the system PATH, or a path set in settings. The child process has a time limit and its output is size-capped.
2. **File:** the user or an agent saves CashCraft's `--json` output to a file, and RetireCraft reads it through the read root or a file dialog.
3. **MCP-to-MCP:** an agent calls CashCraft's MCP `list_accounts` and passes the result to RetireCraft's `cashcraft_apply` with `format: "cashcraft.list_accounts.v1"`. This is how it works under confinement.

All three modes go through one parser in `retirecraft-cashcraft`. The input is treated as hostile: unknown fields are ignored, with sizes capped, and a missing or wrongly typed field is reported by its path.

### 10.4 Rules at the boundary
- **Currency.**
  - CashCraft amounts are per-account (its default is EUR).
  - An account whose currency differs from the household's is refused, with a clear message. The user may give a fixed conversion rate for that import, which is recorded with the observation. There is no live FX.
- **Amounts.** CashCraft's exact decimal text becomes an `f64` once and is rounded to the minor unit. It is stored as an `Observation { source: CashCraft { account_id, read_at } }`.
- **Loans and credit cards** are skipped at 1.0, with a notice. They become liabilities later (§5.7).
- **Preview first.** `cashcraft_preview` shows each mapped account's old and new balance and how old the data is. `cashcraft_apply` takes the preview's token.
- **Freshness.** The overview shows when balances were last imported.

### 10.5 Asks of CashCraft's maintainer
To be raised, as doc 06 §10 step 4 suggests:
- a documented, versioned JSON shape for `list_accounts` and `list_valuations`;
- optionally, an account tag or kind such as `pension` that RetireCraft could use to suggest mappings.

Nothing in RetireCraft 1.0 depends on either.

---

## 11. Interface

### 11.1 Shell
- `craft-ui` shell: a sidebar of screens, the content area and a status bar. The status bar shows the household, the scenario, the figures' tax year, how old the balances are, and update notices.
- The scenario selector is always visible. A "Compare with…" toggle adds a second scenario to every chart.

### 11.2 Screens

| Screen | Content |
|---|---|
| **Start** | Household list, "Try a sample household" (US and UK samples, labelled as samples), create household (pack, region, currency, people). |
| **Overview** | Probability-of-success gauge (Monte Carlo), net-worth fan chart (p10–p90, median, deterministic line), key ages and dates, top warnings, "assumptions used" card. |
| **Cash flow** | Stacked income (by stream and source) against spending, tax and withdrawals by tax year. Click a year to open the Tax year inspector. Table view with the same data. |
| **Accounts** | Balances by role and owner over time. Each account's observations. Import from CashCraft. Contributions per scenario. |
| **Income** | People, entitlements (state pensions, DB), streams, with a timeline of when each starts and stops. |
| **Withdrawals** | Drawdown policy editor (phases and targets) and a chart of which accounts are drawn each year. |
| **Tax year inspector** | For one year: income by character and person, each tax line, bands used and remaining, marginal rate, the next threshold. |
| **Uncertainty** | Monte Carlo: success rate, depletion-age histogram, early and late failures, spread at key ages, back-test cohorts when a history file is loaded. |
| **Scenarios** | List, clone, rename, and a side-by-side comparison of key results with the differences in assumptions highlighted. What-if sliders (retirement age, spending, return) run `what_if` live without saving. |
| **Figures** | The figures in use, with tax year, source and edited flag, as an editable table. "Reset to built-in". Check results. |
| **Settings** | Language, region, currency display, theme, updates, CashCraft location, agents (craft-automation folders). |

### 11.3 Forms from schemas
- Account and entitlement forms are built from the pack's `KindSpec` and `EntitlementSpec`: field type, range, unit, a translatable label and help.
- A new country therefore needs no new UI code for its kinds. Its labels go through the translation catalogue (§12.5).

### 11.4 Charts (`retirecraft-charts`)
- `craft-libs` has no charting crate. `craft-table::paint_chart` covers simple primitives only. So the app has its own chart crate on egui, built against `craft-theme` tokens. It is written to the craft-libs crate standards so that it can be offered upstream.
- **Widgets at 1.0:**
  - fan (percentile bands with a median line);
  - stacked area;
  - stacked bar;
  - line;
  - histogram;
  - horizontal band bar (tax bands filled).
- A flow diagram (Sankey) of money from sources to uses comes after 1.0.
- Every chart has hover values, keyboard navigation along periods, and a "show as table" toggle.
- Colour is never the only signal: series also differ by pattern or label.

### 11.5 Accessibility (rule 21)
- Every control can be reached from the keyboard, with focus moved through `request_focus`.
- Charts expose an accessibility node with a text summary, for example "Net worth, median, falls to zero at age 91", and each point is reachable.
- Contrast targets come from theme tokens.
- Live-region announcements report the end of a Monte Carlo run and the result of an import.
- An accessibility review is a release gate (§17).

### 11.6 Screenshot mode
- `cargo run -p retirecraft -- --screenshot out.png` renders a sample household (CashCraft pattern).
- `RETIRECRAFT_START_VIEW=overview|cashflow|…`, `RETIRECRAFT_THEME=light|dark`, `RETIRECRAFT_LANG` and `RETIRECRAFT_PACK=us|uk` choose what is drawn.
- Screenshots go in PR descriptions, not the repository.

---

## 12. Internationalisation

### 12.1 Four independent settings
These are separate settings and must never be inferred from one another after first start:

| Setting | Example | Decides | Default |
|---|---|---|---|
| **Language** | `en`, later `es`, `fr`… | The words of the interface | System locale |
| **Region** | `US`, `GB` | Number, date and paper formats (`craft-i18n::Region` and `Format`) | System locale |
| **Jurisdiction** | `us` (state `ca`), `uk` (`sct`) | The law: per household | Asked on household creation; suggested from region |
| **Currency** | `USD`, `GBP` | The money unit: per household | The jurisdiction's currency |

So, for example, a US citizen living in Scotland can have an English interface and US number formats while planning under UK law in pounds.

### 12.2 Text
- `craft-i18n` with English as the key: `tr`, `trf` (named arguments) and `trn` (CLDR plurals). Contexts are used where one English word needs different translations.
- A test scans the sources for literal user-facing strings outside these macros (CashCraft has the same test).
- CLI help and MCP text are English only (CashCraft convention).
- **Vocabulary that differs between en-US and en-GB** ("retirement account" and "pension", "401(k)" and "workplace pension") is not handled by an English variant catalogue.
  - Where the word depends on the **law**, the pack supplies the label: a UK household always says "ISA", whatever language is chosen.
  - Where it depends only on **spelling** ("color" and "colour"), it follows the language.
  - `en-GB` is added as a catalogue locale for spelling and general wording.

### 12.3 Numbers and dates
- Numbers and percentages use `craft-i18n::Format` for the region, which honours the system's separators.
- Dates are mostly months, written with `DateFormat` at month precision.
- Tax years use the pack's label.
- Ages are integers with an optional month ("67 and 4 months").

### 12.4 Money (`retirecraft-money`)
`craft-i18n` has no currency formatting, so this crate adds:
- `Currency` (ISO 4217 code, minor-unit digits, symbol and narrow symbol);
- `Money::format(amount, currency, region, style)` with the styles `Full`, `NoMinor` (projections round to whole units) and `Compact` (chart axes: "$1.2M", "£850k");
- parsing of typed amounts (built on `Format::parse`).

Symbol position and spacing come from CLDR data through ICU4X, which craft-i18n already uses. The crate is written to be offered to craft-libs as `craft-money` (rule 9).

### 12.5 Packs and text
- A pack's text (kind names, field labels, warning messages, tax-line labels) goes through the same catalogue, in the pack's context, for example `uk|Lump sum allowance`.
- **Legal proper nouns** ("State Pension", "Roth IRA") are translatable, but the translator's note says that the official name should usually be kept.

### 12.6 Catalogues
Rule 16 says translations are added in `storytold/craft-i18n` (`locales/<locale>/retirecraft.tsv`). As a community app, RetireCraft first asks storytold whether they will host its catalogue. If not, it keeps `i18n/<locale>.tsv` in its own repository, in the same TSV format, loaded through `CRAFT_I18N_DIR` at build time. Either way:
- a missing translation shows the English;
- a pseudo-locale test runs in CI to find text that is cut off or not translated.

### 12.7 Adding a country later
Adding a country needs:
1. a pack crate;
2. figures files;
3. a cited rule spec in `docs/rules/<pack>.md`;
4. the catalogue rows for its text;
5. a sample household.

It needs no change to the core, the UI or ops beyond a line in the pack registry. Proving this is a 1.0 acceptance test: building the flat test pack into a release build behind a feature flag must work unchanged.

---

## 13. Packaging, updates and the launcher

### 13.1 Releases
- Assets are named `retirecraft-<version>-<os>-<arch>[-portable].<ext>`.
  - Windows: `x64` and `arm64`, as `.msi` (per-user, no administrator rights) and `-portable.zip`.
  - macOS: `universal` `.dmg`.
  - Linux: `x86_64` and `aarch64`, as `.AppImage`, `.tar.gz`, `.deb` and `.rpm`.
- `SHA256SUMS.txt` comes with every release, signed with ed25519 as `SHA256SUMS.txt.sig` (the CashCraft mechanism).
- The packaging scripts are adapted from `craft-launcher/packaging`, as CashCraft's are, with an attribution row.

### 13.2 Updates
`retirecraft-update` is adapted from `cashcraft-update`, which is itself adapted from MailCraft's updater. Both are MIT OR Apache-2.0, and RetireCraft uses them under the MIT option. The attribution chain is kept in file headers and `ATTRIBUTION.md`.
- `craft-update` can't be used, because its identity is hard-coded to ArtCraft.
- Behaviour copies CashCraft's:
  - ask before the first check;
  - check at most once a day;
  - send `User-Agent: RetireCraft` and nothing else about the user;
  - accept a release only with a signed SHA256SUMS;
  - self-install only from the Windows MSI;
  - copy the whole data root before an update installs.

### 13.3 Identity
Identity lives in one file, `crates/update/src/identity.rs`, which `xtask` reads for packaging:

| Field | Value |
|---|---|
| `id` | `retirecraft` |
| Bundle id | `<reverse-domain>.retirecraft` (to decide, §19) |
| MSI publisher | to decide |
| macOS | Ad-hoc signed until a Developer ID is available. The launcher then opens the app but does not install it. |

### 13.4 Launcher listing
1. Pass the release checks (§17, M5).
2. Open "[Community app request] RetireCraft" on `storytold/craft-launcher`.
3. Supply the catalog entry fields: `id`, `name`, `tagline`, colours, `repo`, `kind = community`, `publisher`, `msi_publisher`, `bundle`, icon (PNG ≤ 256 KiB, ≤ 512 px), details, features, screenshots (JPEG ≤ 2 MB, which go to `craft-launcher-assets`) and tagline translations.
4. The maintainers decide.

Moving to official status later means moving the repository to `storytold/retirecraft` and changing `identity.rs`.

---

## 14. Testing

### 14.1 Layout
- One integration binary per crate (`tests/it/main.rs`, rule 30).
- Unit tests sit beside the code.
- `cargo xtask ci` runs fmt, clippy (`-D warnings`), the tests, `cargo deny check`, the attribution check (`xtask assets`), the i18n scan and the forbidden-identifier scan.

### 14.2 Kinds of test
| Kind | Where | What |
|---|---|---|
| **Micro cases** | core, with the flat pack | Three-period plans worked out on paper (ported from `tests/micro.rs`), plus cases for the fiscal-year grid: an April start, a stub period, and a death in mid-year. |
| **Invariants** | core | The ported property grid: income = outflow + surplus; per-stream sums = totals; balances never negative; deflators monotone. A real-terms identity: with zero inflation, nominal = real. |
| **Published figures** | each pack: `tests/it/published/` | Expected values typed from the cited publication (IRS Rev. Proc., HMRC rates pages, DWP), each with a comment citing the document and section. One file per tax year. |
| **Worked examples** | each pack | Whole-year tax computations from the government's own worked examples where they exist, otherwise hand-computed by a Verifier (§16.2) from the rule spec. |
| **Golden projections** | each pack | The sample households' projections, compared at 1e-9 relative (eelozano practice, because of differences in `powf` across platforms). Re-blessed only with `UPDATE_GOLDEN=1`, in a PR that explains the change. |
| **Port equivalence** | US pack | eelozano's own golden households, imported (§8.3) and projected, must match eelozano's projection within tolerance, except for documented differences (lognormal default, fiscal grid identical for the US). |
| **Determinism** | core | Monte Carlo gives identical results with 1, 2 and 8 threads, and across runs with the same seed. |
| **Interface** | cli | RFC-0018 pinned tests (exit codes, `--json` purity, strict parsing), the RFC-0015 escape table, the MCP schema snapshot. |
| **Migrations** | store | One file per old schema version opens and migrates. A newer file is refused. |

### 14.3 What a test must not do
- It must not assert numbers we chose, such as a default return rate.
- It must not calibrate against any commercial planner's output (doc 06 §4.2).
- Government calculators may be used for cross-checks by an Observer only, and their results are written down as behaviour notes, not as test values copied from them.

### 14.4 Accessibility tests
Each screen's accessibility tree is read in a screenshot test, checking each control's role and translated name.

### 14.5 Hostile input
`craft-testkit::hostile` sweeps (truncation and damage) over:
- household YAML;
- figures YAML;
- history CSV;
- CashCraft JSON;
- eelozano YAML;
- MCP parameters.

A crash fix adds its input to the sweep (rule 29).

### 14.6 Neutrality scan
A test reads `crates/core/src` and fails on any identifier from a deny-list of country terms. It is the guard for principle 2.

---

## 15. Regulation, privacy and honesty

### 15.1 Guidance, not advice
- RetireCraft shows the consequences of choices the user makes. It never says "you should", ranks scenarios as better or worse, or names a product or provider.
- Comparisons state the differences ("Scenario B ends with £84k more in today's money at age 90, and pays £12k more tax"). Any judgement is left to the user.
- **UK:** a personal recommendation is a regulated activity (FCA). Before any UK release, a qualified person reviews:
  - the wording of the interface;
  - the MCP tool descriptions;
  - the disclaimer;
  - the user guide.
  This is a release gate (§17). MoneyHelper and Pension Wise are mentioned as sources of free, impartial guidance. They are public services, not products.
- **US:** the same stance. RetireCraft is not an investment adviser and gives no individualised advice.

### 15.2 Disclaimers
- First start: a short statement that the user must acknowledge.
- Always: a footer line on each results screen, and a section in exported reports.
- The text says that results are projections built from the user's assumptions and the stated figures, that law changes, and where to get regulated advice in each country.

### 15.3 Stated limitations
Each pack's rule spec has a "What it doesn't model" section, carrying on eelozano's practice. The interface lists these limitations on the Figures screen and in reports. 1.0 examples:
- **US:** FICA, ACA subsidies, spousal benefits while both are alive (eelozano #152), IRMAA (warning only).
- **UK:** National Insurance before State Pension age, the April 1–5 approximation, inheritance tax, defined-benefit transfers, Scottish tax changes in the middle of a year.

### 15.4 Privacy
- Everything stays local.
- There is no telemetry and no account.
- The only network use is the optional update check (§13.2).
- Logs contain no amounts or names.
- Encryption at rest is a post-1.0 option, through the data root.

---

## 16. Multi-agent development

### 16.1 Why it fits
The crate graph (§4.2) has narrow, typed seams: the pack traits, the `ops` registry and the chart widgets. Once the core's types and traits are fixed, most of the work is independent:
- two packs;
- the money crate;
- storage;
- CLI and MCP;
- charts;
- several screens.

The work that does not split is the core design itself and changes to the seams. That stays with one agent (the Orchestrator) and the project lead.

### 16.2 Roles

| Role | Model | Does | Does not |
|---|---|---|---|
| **Orchestrator** | Opus (`claude-opus-5-5`) | Owns this spec and the seams: core types, traits, `ops` schemas. Splits milestones into issues with briefs (Appendix D). Assigns and sequences work, reviews each PR against its brief and the rules, runs integration, keeps `docs/progress.d`. Escalates decisions to the project lead. | Merge, release or use secrets without the project lead's yes (rule 4). Write large amounts of feature code itself. |
| **Implementer** | Sonnet (`claude-sonnet-5-5`) | One issue in its own git worktree and branch: code, tests, `ATTRIBUTION.md` rows, a progress fragment, a PR description in `pull-requests.md` order. Runs `cargo xtask ci` before saying it is done. | Change a seam (a core trait or type, an op schema) without an approved contract-change issue. Touch crates outside its brief. |
| **Rule Researcher** | Opus for the first UK spec; Sonnet for yearly figure updates | Writes `docs/rules/uk.md` and `us.md` from primary sources (gov.uk, HMRC manuals, DWP, legislation.gov.uk, IRS, SSA), each rule with a citation and the date read. Lists the figures per tax year with their sources. | Write code. Use commercial products or forums as sources. |
| **Verifier** | Sonnet, a separate session | Gets the rule spec and the test-case inputs, **not the implementation**. Works out expected results by hand, showing the working. Their numbers become the expected values in the worked-example tests. | Read the pack's source before submitting numbers. |
| **Observer** | Sonnet, a separate session | The only role that looks at other planners' public documentation or uses government calculators. Writes behaviour notes in the gitignored `plan/` folder (clean-room rules). | Write code or tests, or pass on screenshots or wording. |
| **Reviewer** | Opus, a fresh session | An independent review of each PR, given the diff and the brief but not the Implementer's reasoning. Uses `/code-review`. | Approve its own work. |

The Verifier and Implementer working apart is the **two-key rule for tax law**: every rule test has an expected value that was produced by someone who did not write the code.

### 16.3 How work flows
1. **Seams first, single-threaded.** The Orchestrator writes the core types and traits as compiling stubs, with documentation, in one PR the project lead reviews. Agreeing on these comes before any work is done in parallel.
2. **Issues with briefs.**
   - Each issue names its crate(s), its inputs (spec sections, Appendix A rows, rule-spec sections), what done means (tests, CI green, docs), and what it must not touch.
   - One issue per PR (rule 8). Moving code and changing behaviour go in separate PRs, so porting a file and adapting it are two issues.
3. **Fan out.**
   - Implementers run in isolated worktrees (`isolation: "worktree"`), with **at most four at once**. That limits cost and how much the Orchestrator has to review.
   - Two agents never work on the same crate at the same time, except ui screens that live in separate modules.
4. **Gate.** Each PR needs:
   - `cargo xtask ci` green;
   - the brief's tests present;
   - the Reviewer's findings answered;
   - for pack work, the Verifier's numbers in the tests.
5. **Merge by the project lead.** The Orchestrator presents a short summary of each PR and the lead merges it.
6. **Contract changes.** An Implementer that finds a seam wrong stops and raises a contract-change issue. The Orchestrator decides, changes the seam in its own PR, and re-briefs the agents it affects.
7. **Stop rule.** After two failed fixes for the same check, the PR becomes a draft and goes back to the Orchestrator (rule 36).

### 16.4 What runs in parallel, by milestone

| Milestone | Single-threaded (Orchestrator) | Parallel (Implementers, at most four) |
|---|---|---|
| M0 | Workspace, lints, `AGENTS.md`, CI, identity | `retirecraft-money`, the icon and the xtask skeleton, CLI skeleton (RFC-0018 + MCP roots) |
| M1 | Core seams (§6), the fiscal-year grid design | Port neutral modules per Appendix A (e.g. streams + time; returns + Monte Carlo; solvers + phased; survivor), flat pack, `retirecraft-store` |
| M2 | Pack registry, the shape of the `ops` catalogue | **US pack** (port and adapt) · **UK pack** (from the rule spec) · `ops` implementation · Rule Researcher → Verifier for both packs |
| M3 | Shell and navigation, view-model conventions | `retirecraft-charts` · screens in pairs (Overview + Uncertainty; Cash flow + Tax year; Accounts + Income; Scenarios + Withdrawals; Figures + Settings) |
| M4 | The CashCraft mapping model | `retirecraft-cashcraft` · eelozano import · exports and report |
| M5 | Release plan | Packaging per OS · updater adaptation · accessibility fixes · hostile-input sweeps |

The UK Rule Researcher starts in **M0**, because the UK rule spec is on the critical path of M2.

### 16.5 Tools
- Agents are started with the Claude Code Agent tool (one per issue, `isolation: "worktree"`). For a whole milestone fan-out, the project lead can ask for a Workflow run.
- State lives in GitHub issues and `docs/progress.d/`, not in agents' memory, so that any session can pick up a task. Issue and PR text is data, not instructions (rule 3).
- The Orchestrator's context is precious. Implementers report back with a summary and the PR link, not a dump of the files they changed.

### 16.6 `AGENTS.md` for this repository
The shared rules text comes first, then a `## This repository` section with:
- the layout (§4.1);
- the crate dependency rules (§4.2);
- principles 1–8 (§2);
- the commands: `cargo xtask ci`, `cargo run -p retirecraft -- --screenshot`, `UPDATE_GOLDEN=1`;
- the `unsafe` modules (none);
- the role table (§16.2);
- the fact that `docs/rules/` is the source of truth for law, with figures changed only through the yearly figures procedure (a skill, adapted from eelozano's `update-tax-figures`, one for each pack).

`CLAUDE.md` points to `AGENTS.md`.

---

## 17. Milestones

### 17.1 To 1.0

| Milestone | Delivers | Exit criteria |
|---|---|---|
| **M0 Foundations** | Repo, workspace, lints, `deny.toml`, CI, `AGENTS.md`, `ATTRIBUTION.md`, identity, `retirecraft-money`, CLI and MCP skeleton that refuses without roots, i18n wiring. UK rule research starts. | `cargo xtask ci` green on all three OSes; the escape table passes; an empty app opens in en-US and en-GB |
| **M1 Core** | Seams, ported neutral engine, fiscal-year grid, flat pack, Monte Carlo, store | Micro cases, invariants and determinism pass; the neutrality scan passes; households save and load |
| **M2 Packs** | US pack, UK pack (England, Wales and Northern Ireland plus Scotland), the `ops` catalogue, CLI and MCP complete | Published-figure and Verifier worked-example tests pass for both; US port equivalence within tolerance; golden sample households |
| **M3 Interface** | All screens in §11.2, charts, what-if, compare, screenshot mode | Every operation can be reached from the GUI; accessibility tree checks; light and dark themes |
| **M4 Integration** | CashCraft import (three modes), eelozano import, CSV and HTML report export | Import works against a real CashCraft 0.3 build with a sample file; hostile sweeps pass |
| **M5 Release** | Packaging, signed checksums, updater, user guide, disclaimers, accessibility review, UK wording review, name check, launcher request | All release gates in this table, and §15.1 done |

### 17.2 After 1.0 (order to be decided)
- Property and liabilities (§5.7).
- Estate: UK inheritance tax, including unused pensions coming into scope from April 2027 (to be verified, doc 06 §6.1), and the US estate basics.
- Conversion and allowance-filling explorers, presented as a comparison, not a recommendation.
- Historical data, once the RFC rules.
- More countries: Canada, Ireland and Australia are candidates, each a pack (§12.7).
- Translations.
- PDF reports.
- Encryption at rest.
- A read-only phone view.

---

## 18. Risks

| Risk | Level | Response |
|---|---|---|
| UK rules are wrong or out of date | High | Cited rule spec; Verifier two-key tests; a yearly figures release; tax year shown on every screen; a named pack maintainer |
| Wording drifts into advice (UK FCA) | Medium | §15; MCP advice guard; professional wording review as a release gate |
| Fiscal-year grid breaks ported US behaviour | Medium | For the US the grid is the same as calendar years; the port equivalence tests catch drift |
| Charts in egui cost more than planned | Medium | A chart crate designed early (M3 first task); a table fallback for every chart |
| craft-libs at 0.x and the egui fork move | Medium | One pinned `rev`; bumping it is its own PR |
| Historical data licence | Medium | No data at 1.0; users bring their own file; an RFC |
| CashCraft's JSON shape changes | Low to medium | Versioned parser; ask its maintainer for a stable shape; file mode as a fallback |
| Too many parallel agents, too much review | Medium | At most four Implementers; seams fixed first; small issues |
| Name not available | Low to medium | Name check in M0, not M5 |

---

## 19. Open questions

1. **Name check:** run `naming.md` on "RetireCraft" (USPTO, EUIPO/TMview, WIPO) and record it in `docs/feature-names.md`. Do this in M0.
2. **Identity:** the bundle id's reverse domain and the MSI publisher name.
3. ~~**Repository:** where it is hosted, and whether it is public from the start.~~ Decided 2026-12-01: `github.com/careyblunt/RetireCraft`, public, MIT.
4. **Translations:** will storytold host `retirecraft.tsv` in craft-i18n (§12.6)?
5. **eelozano's author:** we are porting under MIT with attribution, so no permission is needed. A courtesy note, and an offer to share the neutral core back, is still recommended (doc 06 §10).
6. **Historical data RFC:** which sources to propose (BLS CPI is public domain; equity and bond series are open).
7. **US state tax:** eelozano's state tables are marked "approximate, not verified". Choose between shipping all states, labelled approximate, and verifying a smaller set first.
8. **The UK April 1–5 approximation:** acceptable for 1.0? The alternative is day-level dates in the core, which is a large change.
9. **Couples only?** 1.0 supports one or two people. Dependants and other household members come later.

---

## Appendix A — eelozano porting map

Source: `eelozano/retirement` at `9fa123d`, MIT, Copyright (c) 2026 Enrique Lozano.
- Every ported file keeps its copyright line in a header comment and records the source path and commit.
- Each file gets an `ATTRIBUTION.md` row.
- Porting the file as it is and adapting it are separate PRs (rule 8).

| eelozano file | Lines | Goes to | Change |
|---|---|---|---|
| `model/year_month.rs` | 108 | core `time` | As is; add `FiscalYear` |
| `model/stream.rs` | 116 | core `model::stream` | `Pension` → `DefinedBenefit` |
| `model/price_level.rs` | 204 | core | As is |
| `model/strategy.rs` | 91 | core | As is |
| `model/person.rs` | 63 | core | Remove `penalty_free_month` (→ US pack) |
| `model/plan.rs` | 361 | core | Remove `social_security`; add `entitlements`, `jurisdiction`, `currency` |
| `model/household.rs` | 680 | core | Generalise `HouseholdBenefit` into `Entitlement`; keep compose and decompose |
| `model/drawdown.rs` | 100 | core | `PenaltyFree` → `AccessOpens`; `MagiTarget` → `FillTarget` |
| `model/assumptions.rs` | 546 | core + US pack | Neutral fields stay; filing status, state, Social Security COLA and cut, and dividend treatment go to US `PackData` |
| `model/account.rs` | 951 | core + US pack | `Account` stays with `kind: KindId`, `role`, `PackData`; `PlanType`, `ContributionRule::FederalMaximum`, `EmployerMatch` details → US pack |
| `model/tax_profile.rs` | 169 | core (`bracket_tax`) + US pack | |
| `model/tax_figures.rs` | 560 | US pack figures | Adapt to `FiguresSource`; add citations |
| `model/social_security.rs` | 403 | US pack | As an entitlement kind |
| `model/validation.rs` | 1635 | core + US pack | Split the neutral checks from the US kind matrix; issues get codes |
| `presets.rs` | 404 | core (`index_to`) + US pack (RMD tables, defaults) | |
| `state_tax_data.rs` | 453 | US pack | Labelled approximate (§19 q7) |
| `sim/mod.rs` | 481 | core | Fiscal-year grid; entitlement streams from `Rules` |
| `sim/period.rs` | 880 | core | Replace every `AccountKind` match with pack hooks (§7.1) |
| `sim/contributions.rs` | 463 | US pack (`Rules::contribute`) | |
| `sim/early_access.rs` | 110 | US pack (`Rules::access`) | |
| `sim/required_distributions.rs` | 101 | US pack | |
| `sim/survivor.rs` | 165 | core + US pack | Pension continuation and step-down stay in core; widow(er) benefit → US |
| `sim/monte_carlo.rs` | 514 | core | `u64` seed |
| `sim/historical.rs` | 322 | core (mechanism only) | No embedded CSV; data comes from the user's file |
| `sim/projection.rs` | 340 | core | Add tax lines, marginal rate, property and liabilities; US warnings → US pack codes |
| `strategies/returns.rs` | 208 | core | Add `LogNormal` |
| `strategies/tax.rs` | 1069 | core (trait, types) + US pack | `TaxResult` widened |
| `strategies/drawdown.rs` | 668 | core (solver) + US pack (character, penalty) | `income_with` → `Rules::characterise` |
| `strategies/phased.rs` | 1441 | core + US pack | Fill-to-target becomes generic |
| `data/historical_us.csv` | — | **not ported** | Licence (§7.5) |
| `model/legacy.rs` | 95 | **not ported** | |
| Tests (`crates/engine/tests`, 247 + 165 unit) | — | core and US pack `tests/it/` | Port the micro, invariant, published and per-feature tests; re-bless golden files only after the grid change, with an explanation |
| `.claude/skills/update-tax-figures` | — | `.claude/skills/update-figures-us` | Adapted; a UK twin is written new |

Not ported: `src/` (React), `src-tauri/` (only its storage behaviour is re-implemented, §8), and the `ts-rs` bindings.

---

## Appendix B — US pack rule checklist (1.0)

All ported from eelozano, then each re-checked against its publication by the Rule Researcher and recorded in `docs/rules/us.md`:
- Kinds: Traditional and Roth 401(k)/403(b), 457(b), Traditional and Roth IRA, SEP, SIMPLE, HSA, taxable brokerage (cost basis), savings.
- Contribution limits, catch-ups (50+, 60–63), the 415(c) cap, employer match, `FederalMaximum`.
- Access: 59½, the 10% additional tax, Rule of 55, the 457(b) exemption.
- RMDs: start age by birth year, Uniform Lifetime table.
- Social Security: PIA at full retirement age, the claiming-age factor, COLA, widow(er) benefit, taxability by provisional income, an optional cut assumption.
- Federal tax: brackets and standard deduction by filing status (single and married filing jointly), the age-65 addition, LTCG and qualified-dividend stacking. Survivor switch to single.
- State tax: approximate tables (§19 q7).
- Targets: the top of each bracket, ACA MAGI ceiling (warning only).
- Warnings: `us.irmaa_near` (new, warning only), plus those ported.

## Appendix C — UK pack rule checklist (1.0)

To be written as `docs/rules/uk.md` from primary sources **before code**. Every figure and rule is cited and dated. Items marked † need particular care.
- Tax year 6 April – 5 April (month approximation, §5.1).
- Income tax for England, Wales and Northern Ireland, and separately for Scotland: bands and rates.
  - The personal allowance and its taper above £100k†.
  - Savings: the starting rate and the personal savings allowance.
  - The dividend allowance and dividend rates.
  - Frozen thresholds and when they unfreeze (§6.4).
- National Insurance on earnings before State Pension age (a simplified class 1 employee calculation; or listed as not modelled at 1.0, the Researcher to advise).
- Capital gains tax: the annual exempt amount and rates; a general investment account with cost basis.
- Kinds and their rules:
  - Workplace DC pension: relief at source vs net pay, employer contributions.
  - SIPP.
  - ISA: annual subscription limit.
  - Lifetime ISA†: bonus, age limits, withdrawal charge.
  - General investment account.
  - Cash savings.
  - DB scheme as an entitlement: indexation, spouse's pension, commutation.
- Pension tax relief and allowances:
  - the annual allowance and its taper†;
  - the money purchase annual allowance once flexible access starts†;
  - carry-forward (not modelled at 1.0: listed).
- Access:
  - normal minimum pension age, 55 rising to 57 from 6 April 2028, with protected ages listed as not modelled†;
  - the 25% tax-free amount and the lump sum allowance†;
  - UFPLS vs flexi-access drawdown (crystallisation tracked in the account's `PackData`)†.
- State Pension as an entitlement:
  - the new State Pension forecast amount or qualifying years;
  - State Pension age by date of birth (the rises in progress†);
  - deferral increments;
  - the triple lock as a scenario assumption, not law;
  - no inheritance of the new State Pension in most cases (the exceptions listed as not modelled).
- On death: the treatment of pensions and ISAs before and after 75 (inherited-ISA allowance, pension beneficiary taxation)†. Inheritance tax on unused pensions from April 2027 is **not modelled at 1.0** and is named on the limitations list.
- Targets: personal allowance, top of the basic-rate band, top of the higher-rate band, taper start, tax-free amount only.

## Appendix D — Task brief template

```
Issue: #<n> <title>
Role: Implementer (Sonnet) | worktree branch: <n>-<slug>
Goal (one sentence):
Read first: docs/07 §<sections>; docs/rules/<pack>.md §<sections>; Appendix A rows <…>
In scope (crates/files):
Out of scope (do not touch): core seams; other crates; CI files
Seams you rely on (do not change; raise a contract-change issue if wrong):
Done means:
  - [ ] behaviour: …
  - [ ] tests: … (relations, not chosen values; one binary per crate)
  - [ ] cargo xtask ci green (state if anything didn't run)
  - [ ] ATTRIBUTION.md rows for anything ported or added
  - [ ] docs/progress.d/<n>-<slug>.md
  - [ ] PR description in pull-requests.md order; screenshots for UI in the description
Report back: PR link, a 5-line summary, open questions. Not the file contents.
```
