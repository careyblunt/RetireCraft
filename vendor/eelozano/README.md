# eelozano/retirement engine: reference copy

A read-only copy of the engine of [eelozano/retirement](https://github.com/eelozano/retirement) at
commit `9fa123d47e57d1d917932e8ee9ee00bbceecff3b` (2026-11-09, "Route every Monte Carlo run
through one runner (#204)"), copied on 2026-12-02. MIT licence, Copyright (c) 2026 Enrique Lozano
(`LICENSE`).

It is here so that each port issue can adapt one module into RetireCraft's crates and list, in its
PR, every change in behaviour against this copy (docs/07 §16.3, Appendix A).

- **Never compiled, linted or formatted.** It sits outside the Cargo workspace, so `cargo xtask ci`
  doesn't build it. It will not compile as it is: see below.
- **Never edited.** Every file is byte for byte as at the commit above. A port changes the copy in
  `crates/`, never this one.
- **Deleted before 1.0** (docs/07 §16.3).

## What was copied

| Path here | Path in eelozano/retirement |
|---|---|
| `LICENSE` | `LICENSE` |
| `docs/ARCHITECTURE.md` | `docs/ARCHITECTURE.md` |
| `crates/engine/` | `crates/engine/` (source, tests, `Cargo.toml`) |
| `fixtures/demo/demo-household.yaml`, `fixtures/demo/golden-projections.csv` | the same paths: the demo household and its golden projection, for the port-equivalence tests (docs/07 §14.2) |
| `.claude/skills/update-tax-figures/SKILL.md` | the same path: the yearly figures procedure, to be adapted (docs/07 Appendix A) |

## What was left out

- `crates/engine/data/historical_us.csv`. Its source is Robert J. Shiller's data, which has no
  licence that can be shown, so it can't be distributed here (docs/07 §7.5). `src/sim/historical.rs`
  embeds it with `include_str!`, which is one reason this copy doesn't compile.
- The React front end (`src/`), the Tauri shell (`src-tauri/`), the screenshots and the build
  files, which RetireCraft doesn't port (docs/07 Appendix A).
