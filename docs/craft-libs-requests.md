# Changes RetireCraft needs from craft-libs, and the debt it carries until then

RetireCraft builds its window from craft-libs: craft-ui for the widgets and panels, and craft-theme for the colours, sizes and fonts. Some things the app needs are missing there or fall short. We don't post to craft-libs ourselves; the project lead raises each request. We don't know how long a change will take, so the app works around each gap now. This document records:
- every change we need, in enough detail to raise it;
- the workaround the app uses meanwhile, and where it is;
- what to undo when craft-libs has the change.

The pinned craft-libs rev is the one in `Cargo.lock`, 58cc5b81 when this document was written. The suite default theme is `craft.artcraft`.

## How to use this document

- **A new gap gets the next free ID** (CL-n) and an entry in the same PR that adds its workaround. An ID is never reused.
- **A workaround in the code cites its ID** in a comment, for example `// craft-libs CL-3: …`, so `git grep "CL-[0-9]"` finds every one. Workarounds written before this document are listed by file in their entries.
- **A request is resolved by a craft-libs `rev` move** (AGENTS rule 10). That PR undoes the workaround as its entry says, and moves the entry to "Resolved" with the rev that fixed it.
- **A gap the app can't work around** is still listed, with its user-visible cost, and has a `docs/gaps.d/` entry where the user notices it.

## Summary

| ID | Part | What we need | Workaround in the app | Debt |
|---|---|---|---|---|
| CL-1 | craft-ui `ui-panels`: `Section`, `GroupBox`, `Panel` | A heading-level setting on a titled container | None for `Section`; an app panel for #347 | Medium |
| CL-2 | craft-theme: `line.border`, `radius.panel` | A panel edge that can be seen on the page in both modes, and rounded panel corners | The app panel uses another line token and radius | Low |
| CL-3 | craft-ui `ui-widgets`: `ToggleButton` | A flat (ghost) toggle style | Flat toggles drawn as ribbon controls | Medium |
| CL-4 | craft-theme: `accent.border` | 3:1 against the surfaces it sits on | The on state is shown by an icon's shape | Low |
| CL-5 | craft-theme: `line.control_edge` | 3:1 for a text field's edge | None | Accessibility gap |
| CL-6 | craft-theme: `state.hover`, `state.stripe` | Light-mode stripes and row hover that show | None | Visible gap |
| CL-7 | craft-ui `list`: `ListRow` | Measure tabular figures as they are painted | Amount columns use proportional figures | Low |
| CL-8 | craft-ui: `NumberField` | A formatter hook or currency unit | Money fields are text fields | Medium |
| CL-9 | craft-ui: the date picker | `has_popup` on its trigger button | Screenshot mode tells it from a fold | Low |
| CL-10 | craft-ui `ui-widgets`: notices | A dismiss button named for its notice | None | Accessibility gap |
| CL-11 | craft-ui: charts | A sensing wrapper or chart component for pointer readouts | Click read from hover sense; no hover readout | Medium |

Debt: **Low** means the workaround is small and undoing it is mechanical. **Medium** means it adds app code, or relies on craft-ui behaviour that could change under us. A **gap** has no workaround, so users see the shortfall.

## Requests

### CL-1: a heading level for titled containers

- **Part:** craft-ui `ui-panels`: `Section` (`sections/section.rs`), `GroupBox`, `Panel`.
- **Problem:** each fixes its title's AccessKit heading level, and none can be told another one:
  - `Section`: level 4 in our trees;
  - `GroupBox`: level 3;
  - `Panel`: level 2.
  
  RetireCraft's screens have an outline (#316, #323): the screen title is level 1 and its sections are level 2. A container whose title lands at another level makes the outline skip a level (AGENTS rule 21). The accounts test that no level is skipped fails, and a screen reader's heading list misleads.
- **Evidence:**
  - #356: "Top warnings" (2) is followed by "Assumptions used" (4).
  - #347: a prototype of a chart in a `GroupBox` gave "Simulated paths that last" level 4, where `main` has it at level 2.
- **We ask for:** a `level(n)` setting on each, or have each take its level from the outline it sits in.
- **Also:** `Panel::new` always makes a scrolling area that fills the height and adds an F6 stop. A panel used only to frame a chart needs neither, so we ask for both to be optional.
- **Workaround:**
  - `Section` (the fold-away "Assumptions used" and "Figures used", #344): none. The skipped level is an accepted gap until this lands (#356).
  - Chart and table panels (#347): an app-local panel drawn from theme tokens, whose title goes through the app's outline at the right level. It departs from AGENTS rule 9 (no app copies of widgets), and its comment cites CL-1.
- **Undo:** replace the app panel with `GroupBox` or `Panel` at the right level and delete it; close #356.

### CL-2: a panel edge that shows, and rounded panel corners

- **Part:** craft-theme `line.border` and `radius.panel`, as `GroupBox`'s `Frame` surface uses them.
- **Problem:** in dark mode `line.border` is the same colour as `surface.background`, the page under the content, so a framed panel has no visible edge. In light mode it barely shows. `radius.panel` is 0, so panels have square corners.

  | `line.border` against | Light | Dark |
  |---|---|---|
  | `surface.background` | 1.12 | 1.00 |
  | `surface.canvas` | 1.00 | 1.47 |
  | `surface.panel` / `chrome` | 1.28 | 1.31 |
  | `surface.raised` | 1.34 | 1.55 |
- **The bar (lead, 2026-12-06):** a panel's border must be **visible, like FigCraft's**; it need not reach 3:1. A border that only groups things is decoration, so WCAG 1.4.11 doesn't apply to it. FigCraft's panel edges are about 1.25:1 in light and 1.44:1 in dark. The dark-mode 1.00 above fails even this bar.
- **We ask for:** a panel-edge token clearly distinct from the page in both modes, at least as visible as FigCraft's, and a non-zero `radius.panel`.
- **Workaround:** the #347 app panel draws its edge with the line token that best meets the bar in both modes, and its corners with an existing non-zero radius token. Its PR records which tokens and the ratios. Its comment cites CL-2.
- **Undo:** with CL-1, move to `GroupBox` and drop the token choice.

### CL-3: a flat toggle button

- **Part:** craft-ui `ui-widgets` buttons: `ToggleButton` and `ControlPlace`.
- **Problem:** `Button` has a flat (ghost) style, but `ToggleButton` has none. Asking for flat gives an outlined toggle. The lead's M4 look (#346) wants toggles as flat as the buttons beside them.
- **We ask for:** a ghost or flat variant of `ToggleButton`.
- **Workaround:** `crates/ui-egui/src/flat.rs` draws flat toggles by setting `ControlPlace::Ribbon` around one `show` call. Ribbon is a placement, not a style. Under it craft-ui changes only:
  - the face: SECONDARY becomes GHOST, and side padding narrows;
  - things gated on `RibbonLook`, all zero by default;
  - the `Stacked` arrangement and compact selects, which the wrapper never contains.

  The #365 review checked every reader of `ControlPlace` at 58cc5b81.
- **Risk:** a later craft-ui change that keys layout on Ribbon (row height, stacking, compact fields) would reach these toggles silently. Recheck `flat.rs` on every `rev` move.
- **Undo:** use the new variant in `flat.rs` and remove the Ribbon override.

### CL-4: `accent.border` below 3:1

- **Part:** craft-theme `accent.border`, the edge of an accent plate such as a toggled button's.
- **Problem:** it measures 2.30 to 2.93 against the surfaces it sits on, below the 3:1 that WCAG 1.4.11 asks of a state indicator. #365 measured it with the default accent. #359, which sets the app's purple accent, re-measures it.
- **We ask for:** an `accent.border` that reaches 3:1 against `surface.background`, `surface.panel` and `surface.raised` in both modes.
- **Workaround:** no state relies on that edge alone. Every flat toggle shows its on state by an icon that changes shape (`on_icon` in `flat.rs`: What-if's switch, the row pickers' chevron, "Show as table"'s check).
- **Undo:** nothing to remove; the icons stay as good practice.

### CL-5: a text field's edge below 3:1

- **Part:** craft-theme `line.control_edge`, which craft-ui draws as a text field's edge at rest (`StyleCx::text_well`).
- **Problem:** the edge is 1.38 to 1.94 against the surfaces a field sits on, in both modes. High contrast doesn't lift it. Details: `docs/gaps.d/304-text-field-edge-contrast.md`.
- **We ask for:** `line.control_edge` at 3:1 against `surface.panel`, `surface.background` and `surface.sunken`.
- **Workaround:** none. The app sets no colours of its own (docs/07 C7).

### CL-6: light-mode stripes and hover don't show

- **Part:** craft-theme `state.hover`, and `state.stripe`, which is `state.hover` at 25 %.
- **Problem:** in light mode `state.hover` is the same grey as `surface.background`, where the app's tables sit. Striped rows and row hover show only in dark mode. Details: `docs/gaps.d/307-light-table-stripes.md`.
- **We ask for:** a light `state.hover` distinct from `surface.background`.
- **Workaround:** none.

### CL-7: tabular figures measured as proportional

- **Part:** craft-ui `list`: `ListRow::report_cell_widths` (`list/row/show.rs`) against `ListRow::cell_run`.
- **Problem:** a `numeric()` column paints tabular figures but reports its width in proportional figures. A content-wide column is therefore too narrow, and its widest numbers are cut with "…": the Figures table showed "2026/…" and "£125,1…". Details: `docs/gaps.d/307-tabular-cell-measure.md`.
- **We ask for:** measure each cell with the figures it paints. The fix is about three lines.
- **Workaround:** the content-wide columns in `crates/ui-egui/src/chart.rs` (`Widths::Amounts` and `Widths::Text`) end-align with `ColumnAlign::End` and don't use `numeric()`. Their digits are proportional, so they don't line up.
- **Undo:** put those columns back on `numeric()`.

### CL-8: a number field that can show money

- **Part:** craft-ui `NumberField` and `NumberCodec`.
- **Problem:** a `NumberField` writes its number only through `NumberCodec`, which has no grouping and no currency symbol, and it takes no formatter. Details: `docs/gaps.d/305-money-fields.md`.
- **We ask for:** a formatter and parser hook on `NumberField`, or a currency unit kind.
- **Workaround:** money fields are `TextField`s over `retirecraft-money` (`fields::money_field_at`, `crates/ui-egui/src/screens/fields.rs`). They lose Up and Down steps, drag to scrub, and the spin-button role. The Projection screen's pack form still draws a `NumberField` for a money field; no pack has one today.
- **Undo:** make `money_field_at` a `NumberField` with the formatter, and move the Projection form onto it.

### CL-9: the date picker doesn't say it opens a popup

- **Part:** craft-ui's date picker trigger button ("Pick a date", "Month recorded").
- **Problem:** it exposes an expanded state but not `has_popup`. A screen reader announces it as an expandable section rather than a control that opens a calendar (#361).
- **We ask for:** set `has_popup` (dialog or grid) on the trigger.
- **Workaround:** screenshot mode's fold opener (`apps/retirecraft/src/script.rs`, `disclosures()`) counts a button with an expanded state as a fold only inside a section's heading, so it leaves date pickers closed (#355). The screen-reader cost is a gap.
- **Undo:** let `disclosures()` exclude any control with `has_popup`; close #361.

### CL-10: every notice's dismiss button has the same name

- **Part:** craft-ui `ui-widgets` notices (`notices/words.rs`, `notice.dismiss` = "Dismiss").
- **Problem:** each notice card's dismiss button is named just "Dismiss". With two notices showing, as when two runs each post warnings, a screen reader's list of controls has two buttons of the same name, and nothing says which notice each closes.
- **We ask for:** name the button for its notice, for example "Dismiss: {notice title}", or describe it by the notice.
- **Workaround:** none. A window test in the spending screen work dropped its "no two controls share a name" assertion because of this.
- **Undo:** restore that assertion.

### CL-11: pointer readouts on charts

- **Part:** craft-ui: a chart component, or a sensing wrapper a painted chart can sit in.
- **Problem:** `retirecraft-charts` only paints (docs/07 §4.2), and craft-ui counts raw pointer handling around its runtime as a bypass. Hovering a chart shows no readout. Details: `docs/gaps.d/34-chart-pointer-readout.md`.
- **We ask for:** a sensing wrapper or chart component that gives the pointer's position over the picture without a bypass.
- **Workaround:**
  - The slider under each chart moves the marker and speaks each point.
  - Charts drawn through `series_chart` (`crates/ui-egui/src/screens/fields.rs`) read a click from the picture's hover sense and move the slider to the clicked period.
  - There is no hover readout, and the timeline's events can't be dragged (`docs/gaps.d/158-timeline.md`).
- **Undo:** put the charts in the wrapper and add the hover readout.

## Other upstreams

These aren't craft-libs, but they have the same shape: we can't fix them in this repository, and the lead raises them.

| Where | Problem | Workaround | Record |
|---|---|---|---|
| storytold/egui | The fork takes `accesskit_winit` with default features, which bring a Wayland crate built from LGPL protocol files (AGENTS rule 26). So Linux has no screen-reader tree. | The `accesskit` feature is on for Windows and macOS only. | #319, `docs/gaps.d/319-linux-at-spi.md` |
| storytold/egui (egui-wgpu), or ours | About one in 30 screenshot runs of the dark Timeline panicked: "Failed to create staging buffer". Not yet traced. | None | #308 |
| AccessKit | Its Windows adapter sets a heading's level, but not the property Narrator and NVDA use to move by heading. | None | #316 |

## Resolved

None yet.
