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
- **A gap the app can't work around** is still listed, with what it costs the user. It is also tracked by an open issue or a `docs/gaps.d/` entry, which its entry names.
- **Heading levels here are on the app's scale**, as a screen reader says them: the screen's title is level 1. AccessKit stores a level one lower (zero-based), and its platform adapters add one.

## Summary

| ID | Part | What we need | Workaround in the app | Debt |
|---|---|---|---|---|
| CL-1 | craft-ui `ui-panels`: `Section`, `GroupBox`, `Panel` | Correct zero-based heading levels, and a level setting on a titled container | None for `Section` (#356); an app panel (`crates/ui-egui/src/panel.rs`, #347) | Medium |
| CL-2 | craft-theme: `line.border`, `radius.panel` | A panel edge that can be seen on the page in both modes, and rounded panel corners | The app panel uses `line.frame` and `radius.window` | Low |
| CL-3 | craft-ui `ui-widgets`: `ToggleButton`, `ControlPlace` | A flat (ghost) toggle style | Flat controls drawn as ribbon controls | Medium |
| CL-4 | craft-theme: `accent.border` | 3:1 against the surfaces it sits on | The on state is shown by an icon's shape | Low |
| CL-5 | craft-theme: `line.control_edge` | 3:1 for a text field's edge | None | Accessibility gap |
| CL-6 | craft-theme: `state.hover`, `state.stripe` | Light-mode stripes and row hover that show | None | Visible gap |
| CL-7 | craft-ui `list`: `ListRow` | Measure tabular figures as they are painted | Amount columns use proportional figures | Low |
| CL-8 | craft-ui: `NumberField` | A formatter hook, or a currency unit | Money fields are text fields | Medium |
| CL-9 | craft-ui: the date picker | `has_popup` on its trigger button | Screenshot mode tells it from a fold | Low |
| CL-10 | craft-ui `ui-widgets`: notices | A dismiss button named for its notice | None | Accessibility gap |
| CL-11 | craft-ui: charts | A sensing wrapper or chart component for pointer readouts | Click read from hover sense; no hover readout | Medium |
| CL-12 | craft-ui: the date picker | A calendar button named for its field | Tests exempt "Pick a date" from unique names | Accessibility gap |
| CL-13 | craft-ui: `Text` | A heading component, or a heading role on `Text` | `outline.rs` rewrites the node after drawing | Medium |
| CL-14 | craft-ui `ui-shell`: `AppShell` | A focus-order setting (#151, held by the lead) | The shell runs its own F6 cycle | Medium |
| CL-15 | craft-ui `ui-shell` | Take eframe with its `accesskit` feature | The app turns it on by feature unification | Low |
| CL-16 | craft-ui side menu; craft-theme | A selected row drawn in a light tone of the accent, with small corners | The app paints a ramp step of the seed behind the selected rail row (`show_rail_row`, #375); the rows take a ghost variant with control corners (`RAIL_ROW`, #386) | Medium |
| CL-17 | craft-theme: contrast `RULES`; craft-ui focus ring | Check the accent against the hover (control) fill, and the selected fill where it can; a ring that reaches 3:1 on a filled button | Dark-mode content buttons stay flat (`content_look`, #387); otherwise none | Accessibility gap |
| CL-18 | craft-theme: `accent.soft` | A light-mode tint that shows on the panel | None | Visible gap |
| CL-19 | craft-ui `Env` | Read the resolved accent seed, or the accent ramp | The app sets the seed a second time, as the app value `AccentSeed` | Low |
| CL-20 | craft-theme / craft-ui: wells | A text field filled with `surface.control`, light grey on a white page | None; fields stay white wells | Visible gap |
| CL-21 | craft-ui `ui-shell`: `AppShell` | Choose the body's and the slots' surface, and turn a slot's rule off | The content is shown in a chrome-surface `Stack` that fills the body (`one_surface`, #387) | Low |
| CL-22 | craft-ui `ui-widgets`: push buttons | A filled push button with small corners | Content buttons take a custom variant with control corners, filled in light and flat in dark (`flat::CONTENT`, #387) | Low |
| CL-23 | craft-ui `ui-widgets`: `Notice` (centred) | The centred notice's heading before its message in the tree | None | Accessibility gap |
| CL-24 | craft-ui side menu (`ControlPlace::SideMenu`) | Set the row's type role and its height | The app paints the rail rows' face on plain buttons 32 px high (`show_rail_row`, #397) | Medium |
| CL-25 | craft-theme: `data` colours | An accent-based data ramp: strong marks and light fills in the accent's hue | `retirecraft-charts` builds an accent palette from the accent tokens (`Palette::Accent`, #411) | Low |
| CL-26 | craft-ui `ui-widgets`: list row trailing parts | Trailing parts drawn in the order the keyboard walks them | None; the order is kept for the keyboard and screen reader (Start's row actions, #390) | Low |
| CL-27 | craft-ui: focus; `Text` | A heading the keyboard focus can be moved to, which is not a Tab stop | App widgets over the step and screen headings take the focus; an empty `Lazy` at the form's top brings it into view (`step_heading`, `screen_heading`, #391) | Medium |
| CL-28 | craft-ui `ui-widgets`: `DatePicker` (its `DateCodec`) | Month and year values written and read in the region's numeric form | None; month fields show and take ISO `YYYY-MM` (#425) | Visible gap |
| CL-29 | craft-ui `ui-widgets`: `Grid` | Fill columns that stack below a least width the app gives, and cells as high as their row | Start lays its two short panels in a grid only while each can be `size.dialog.least` wide, and gives both the taller's height from the last pass (`start`, `Panel::least_height`, #424) | Medium |
| CL-30 | craft-ui `ui-widgets`: display | An icon on an accent tile, as a card's or a home screen's mark | The app's panel paints the tile and its icon from tokens (`panel::tile`, #424) | Low |
| CL-31 | craft-ui `ui-contract`: icons | Icons that show a person: `person`, `people` and `child` | Create steps 2 and 3 use `star` and `sun` (#427) | Low |
| CL-32 | craft-ui `ui-widgets`: list row trailing parts | A trailing part the app can give the focus to, by an id the row reports for it | When a task opened from a row's trailing part closes, the focus goes back to the row, not to the part (Households' "Change", #457) | Low |
| CL-33 | craft-ui `ui-widgets`: `DatePicker` | Open an empty field's calendar on a month the app gives, other than today | None; an empty retirement month's calendar opens on today (#470) | Visible gap |
| CL-34 | craft-i18n `Region` | A list of the regions it can format, each with its tag and a name | Preferences takes the region as a tag in a box, with clearer help (#563) | Visible gap |
| CL-38 | craft-ui `ui-widgets`: display parts | A key-figure card: a large figure, a label over it and a line under it, one accessible group named by all three | An app tile in `crates/ui-egui/src/tile.rs`, on the app's panel (#561) | Low |

Debt: **Low** means the workaround is small and undoing it is mechanical. **Medium** means it adds app code, or relies on craft-ui behaviour that could change under us. A **gap** has no workaround, so users see the shortfall.

## Requests

### CL-1: a heading level for titled containers

- **Part:** craft-ui `ui-panels`: `Section` (`sections/section.rs`), `GroupBox`, `Panel`.
- **Problem 1: the levels are off by one.**
  - AccessKit's `level` is zero-based; its Windows adapter adds one (`accesskit_windows` `node.rs`). craft-libs' own `pages` crate allows for this and subtracts one (`pages/src/ui/access.rs`), and so does RetireCraft's `outline.rs`. `ui-panels` doesn't: it writes the number it means as a one-based level, unchanged.
  - `Section` and `GroupBox` use `SECTION_LEVEL = 3` (`sections/group_box.rs`). A screen reader therefore announces level 4.
  - `Panel` takes `TitleRow`'s default of 2 (`title_row.rs`, `panel.rs`). It is announced as level 3.
  - A dialog's title (`dialog/frame.rs`, `TITLE_LEVEL = 1`) is announced as level 2.
- **Problem 2: no container can be given a level.**
  - RetireCraft's screens have an outline (#316, #323): the screen's title is level 1 and its sections are level 2.
  - Even with the off-by-one fixed, a container fixed at one level makes the outline skip a level wherever it sits at another depth (AGENTS rule 21). The accessibility test that no level is skipped then fails, and a screen reader's list of headings misleads.
- **Evidence:**
  - #356: "Top warnings" (level 2) is followed by "Assumptions used" (level 4, a `Section`).
  - #347's prototype put a chart in a `GroupBox`. "Simulated paths that last" came out at level 4, where `main` has it at level 2.
- **We ask for:**
  - subtract one when `ui-panels` writes AccessKit's level, as `pages` does;
  - a `level(n)` setting on `Section`, `GroupBox` and `Panel`, or have each take its level from the outline it sits in.
- **Also:** `Panel::new` always sets `Sizing::Fill`, a vertical scroll area and an F6 pane stop (`panel.rs`), and a caller can't turn them off. A panel used only to frame a chart needs none of them, so we ask for all three to be optional.
- **Workaround:**
  - `Section`, used for the fold-away "Assumptions used" and "Figures used" (#344): none. The skipped level is an accepted gap until this lands (#356).
  - Chart and table panels: an app-local panel, `crates/ui-egui/src/panel.rs` (#347), drawn from theme tokens. Its title goes through the app's outline at the right level. It departs from AGENTS rule 9 (no app copies of widgets), and its comment cites CL-1.
  - A titled panel is a group named by its title, holding a heading of the same name. A table inside it is named the same again, so a screen reader can hear a table's name three times: group, heading, table. craft-ui's titled containers do the same. A level setting, or a way to name a group by its heading, would let this be said once.
- **Undo:**
  - Replace the app panel with `GroupBox` or `Panel` at the right level, then delete it.
  - Close #356.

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
- **Workaround:** the app panel (`crates/ui-egui/src/panel.rs`, #347) draws its edge in `line.frame` ("the frame around a picture") at `stroke.thin`, with corners of `radius.window` (6 in compact, 12 in comfortable). Its comment cites CL-2. Against `surface.background`, `line.frame` is 1.50:1 in light and 1.93:1 in dark in the default theme, which meets the lead's bar.
- **Watch:** in most other built-in dark themes `line.frame` almost disappears against the page: for example vectorcraft-modern-dark 1.00, studio-dark 1.03, graphite-dark 1.11, breeze-dark 1.15, pro-dark 1.17, vectorcraft-modern-medium-dark 1.18, solarized-dark 1.21 and adwaita-dark 1.23. Some light themes are low too, such as adwaita-light at 1.17. `line.control_edge` is at least 1.51 in every dark theme. The app offers only light and dark of the default theme today, so no one sees this yet. A theme picker would need it fixed first (AGENTS rule 14). The panel-edge token asked for above would settle it.
- **Since #387** the content stands on `surface.chrome` (CL-21), not `surface.background`. `line.frame` against it is 1.70:1 in light and 2.53:1 in dark (was 1.50 and 1.93); `line.border` 1.28 and 1.31 (was 1.12 and 1.00).
- **Undo:** with CL-1, move to `GroupBox` and drop the token choice.

### CL-3: a flat toggle button

- **Part:** craft-ui `ui-widgets` buttons: `ToggleButton` and `ControlPlace`.
- **Problem:** `Button` has a flat (ghost) style, but `ToggleButton` has none. Asking for flat gives an outlined toggle. The lead's M4 look (#346) wants toggles as flat as the buttons beside them.
- **We ask for:** a ghost or flat variant of `ToggleButton`.
- **Workaround:** `flat()` in `crates/ui-egui/src/flat.rs` sets `ControlPlace::Ribbon` around one `show` call. It wraps the flat toggles and also the top bar's push buttons (Save, Undo, Redo, Warnings in `shell/view.rs`), so the bar's buttons and toggle match. Ribbon is a placement, not a style. Under it craft-ui changes only:
  - the face: SECONDARY becomes GHOST, and side padding narrows;
  - `push_default` (`buttons/mod.rs`): Ribbon turns off the `PushButtonLook::Filled` default, which the app doesn't use;
  - things gated on `RibbonLook`, all zero by default;
  - the `Stacked` arrangement and compact selects, which the wrapper never contains.

  The #365 review checked every reader of `ControlPlace` at 58cc5b81.
- **Risk:** a later craft-ui change that keys layout on Ribbon (row height, stacking, compact fields) would reach these toggles silently. Recheck `flat.rs` on every `rev` move.
- **Undo:** use the new variant in `flat.rs` and remove the Ribbon override.

### CL-4: `accent.border` below 3:1

- **Part:** craft-theme `accent.border`, the edge of an accent plate such as a toggled button's.
- **Problem:** WCAG 1.4.11 asks 3:1 of a state indicator, and `accent.border` falls short on most surfaces. Ratios with the default accent, from the token dumps:

  | Against | Light | Dark |
  |---|---|---|
  | `surface.background` | 2.58 | 3.01 |
  | `surface.panel` / `chrome` | 2.93 | 2.30 |
  | `surface.raised` | 3.09 | 1.94 |
  | `surface.canvas` | 2.30 | 4.42 |

  #359, which sets the app's purple accent, measures these again.
- **We ask for:** an `accent.border` that reaches 3:1 against `surface.background`, `surface.panel` and `surface.raised` in both modes.
- **Workaround:** no state relies on that edge alone. Every flat toggle shows its on state by an icon that changes shape. Each call site passes craft-ui's `ToggleButton::on_icon` an icon defined in `flat.rs`: What-if's switch, the row pickers' chevron, and "Show as table"'s check.
- **Undo:** nothing to remove; the icons stay as good practice.

### CL-5: a text field's edge below 3:1

- **Part:** craft-theme `line.control_edge`, which craft-ui draws as a text field's edge at rest (`StyleCx::text_well`).
- **Problem:** the edge is 1.38 to 1.94 against the surfaces a field sits on, in both modes. High contrast doesn't lift it. Details: `docs/gaps.d/304-text-field-edge-contrast.md`.
- **We ask for:** `line.control_edge` at 3:1 against `surface.panel`, `surface.background` and `surface.sunken`.
- **Workaround:** none. The app sets no colours of its own (docs/07 C7).
- **Since #387** fields stand on `surface.chrome` (CL-21). The edge is 1.70:1 against it in light (was 1.50 on `surface.background`) and 1.38:1 in dark (was 1.80). A field is still told apart by more than colour: its well's fill differs from the page (white on #f0f0f0 in light, 1.14:1; #454545 on #535353 in dark, 1.25:1), it has its edge and rounded corners, and its visible label names it.

### CL-6: light-mode stripes and hover don't show

- **Part:** craft-theme `state.hover`, and `state.stripe`, which is `state.hover` at 25 %.
- **Problem:** in light mode `state.hover` is the same grey as `surface.background`, where the app's tables sit. Striped rows and row hover show only in dark mode. Details: `docs/gaps.d/307-light-table-stripes.md`.
- **We ask for:** a light `state.hover` distinct from `surface.background`.
- **Workaround:** none.
- **Since #387** tables stand on `surface.chrome` (CL-21). A stripe is 1.04:1 against it in light (was 1.00) and 1.06:1 in dark (was 1.13), and the row hover 1.14:1 and 1.26:1 (was 1.00 and 1.65). The light stripe still barely shows, and the dark stripe falls from 1.13 to 1.06, so dark tables now show their stripes less too.

### CL-7: tabular figures measured as proportional

- **Part:** craft-ui `list`: `ListRow::report_cell_widths` (`list/row/show.rs`) against `ListRow::cell_run`.
- **Problem:** a `numeric()` column paints tabular figures but reports its width in proportional figures. A content-wide column is therefore too narrow, and its widest numbers are cut with "…": the Figures table showed "2026/…" and "£125,1…". Details: `docs/gaps.d/307-tabular-cell-measure.md`.
- **We ask for:** measure each cell with the figures it paints. The fix is about three lines.
- **Workaround:** the content-wide columns in `crates/ui-egui/src/chart.rs` (`Widths::Amounts` and `Widths::Text`) end-align with `ColumnAlign::End` and don't use `numeric()`. Their digits are proportional, so they don't line up.
- **Undo:** put those columns back on `numeric()`.

### CL-8: a number field that can show money

- **Part:** craft-ui `NumberField` and `NumberCodec`.
- **Problem:** a `NumberField` writes its number only through `NumberCodec::format`, which has no grouping and no currency symbol (`behavior/src/codec.rs`). A parser hook already exists (`NumberCodec::parse_with`), but there is no formatter hook. Details: `docs/gaps.d/305-money-fields.md`.
- **We ask for:** a formatter hook on `NumberField` or `NumberCodec`, or a currency unit kind, so a number can show grouping and a currency symbol.
- **Workaround:** money fields are `TextField`s over `retirecraft-money` (`fields::money_field_at`, `crates/ui-egui/src/screens/fields.rs`), including the Projection screen's pack form. They lose Up and Down steps, drag to scrub, and the spin-button role.
- **Undo:** make `money_field_at` a `NumberField` with the formatter.

### CL-9: the date picker doesn't say it opens a popup

- **Part:** craft-ui's date picker trigger button ("Pick a date", "Month recorded").
- **Problem:** it exposes an expanded state but not `has_popup`. A screen reader announces it as an expandable section rather than a control that opens a calendar (#361).
- **We ask for:** set `has_popup` (dialog or grid) on the trigger.
- **Workaround:** screenshot mode's fold opener (`apps/retirecraft/src/script.rs`, `disclosures()`) counts a button with an expanded state as a fold only inside a section's heading, so it leaves date pickers closed (#355). Nothing hides the screen-reader cost; #361 tracks it.
- **Undo:** let `disclosures()` exclude any control with `has_popup`; close #361.

### CL-10: every notice's dismiss button has the same name

- **Part:** craft-ui `ui-widgets` notices (`notices/words.rs`, `notice.dismiss` = "Dismiss").
- **Problem:** each notice card's dismiss button is named just "Dismiss". The button sits inside its notice's named node (`notice.rs`). Still, with two notices showing, as when two runs each post warnings, a screen reader's list of controls has two buttons of the same name, and neither name says which notice it closes.
- **We ask for:** name the button for its notice, for example "Dismiss: {notice title}", or describe it by the notice.
- **Workaround:** none. Tracked in #372. A window test that has two warnings notices showing can't assert that no two controls share a name.
- **Undo:** such tests can assert unique names, and #372 closes.

### CL-11: pointer readouts on charts

- **Part:** craft-ui: a chart component, or a sensing wrapper a painted chart can sit in.
- **Problem:** `retirecraft-charts` only paints (docs/07 §4.2), and craft-ui counts raw pointer handling around its runtime as a bypass. Hovering a chart shows no readout. Details: `docs/gaps.d/34-chart-pointer-readout.md`.
- **We ask for:** a sensing wrapper or chart component that, without a bypass, gives:
  - the pointer's position in the picture's own coordinates while it hovers;
  - a click, with its position;
  - a drag, with its start and current positions.
  
  The chart maps the position to a point, and the slider stays the keyboard route.
- **Workaround:**
  - The slider under each chart moves the marker and speaks each point.
  - Charts drawn through `series_chart` (`crates/ui-egui/src/screens/fields.rs`) read a click from the picture's hover sense and move the slider to the clicked period.
  - There is no hover readout, and the timeline's events can't be dragged (`docs/gaps.d/158-timeline.md`).
- **Undo:** put the charts in the wrapper and add the hover readout.

### CL-12: every calendar button is named "Pick a date"

- **Part:** craft-ui's date picker: `ui-widgets/src/pickers/words.rs`, as used in `date.rs`.
- **Problem:** the calendar button has the same name in every date field. On a screen with several date fields, a screen reader's list of controls has several buttons named "Pick a date", and nothing says which date each one picks. Tracked in #373.
- **We ask for:** name the button for its field, for example "Pick a date: {field label}", or describe it by the field.
- **Workaround:** the tests that check no two controls share a name exempt "Pick a date". The exemptions are in `crates/ui-egui/tests/it/shell.rs`, `income.rs` and `spending.rs`; the first two have a comment saying it is held for the lead. Users still hear the duplicate names.
- **Undo:** remove the exemptions and close #373.

### CL-13: headings

- **Part:** craft-ui `Text`.
- **Problem:** `Text` draws a heading's look through its type role, but its node is always a `Label`. craft-ui has no heading component, so a screen-reader user can't move by heading.
- **We ask for:** a heading component, or a heading role and a level on `Text`, with the level written zero-based as AccessKit expects (see CL-1).
- **Workaround:** `crates/ui-egui/src/outline.rs` draws the same `Text`, then finds its AccessKit node and sets the Heading role and the level itself (#316). This relies on craft-ui internals, such as how it creates the node, which a craft-ui change could break.
- **Undo:** draw headings with the new component and delete the node rewrite in `outline.rs`. Keep the outline's level rules.

### CL-14: Tab order follows the shell's slot order

- **Part:** craft-ui `ui-shell`, `AppShell`.
- **Problem:** Tab and F6 move through the shell's parts in the order of its slots, not in reading order. Tracked in #151, which gives the ask in full. **Held by the lead:** not to be raised with craft-libs yet.
- **We ask for:** an `AppShell` focus-order setting.
- **Workaround:**
  - `key_overrides()` in `crates/ui-egui/src/shell/view.rs` unbinds `NextPane` and `PreviousPane`, and the shell runs its own F6 cycle.
  - `apps/retirecraft/tests/it/shell.rs` records where Tab order departs from reading order.
- **Undo:** set the focus order, remove the F6 override, and close #151.

### CL-15: the shell takes eframe without its accessibility feature

- **Part:** craft-ui `ui-shell` (craft-ui-shell): its eframe dependency.
- **Problem:** craft-ui-shell takes eframe without the `accesskit` feature, so an app built on it hands no accessibility tree to the platform unless it notices and turns the feature on itself (#319).
- **We ask for:** turn on eframe's `accesskit` feature in craft-ui-shell, on the platforms where its adapter is allowed (see the storytold/egui row below for Linux).
- **Workaround:** `apps/retirecraft/Cargo.toml` names eframe with `accesskit`, for Windows and macOS only, so Cargo unifies the feature into the shell's eframe. A guard in `src/main.rs` and the lock test in `tests/it/accessibility.rs` fail if it is off.
- **Undo:** drop the app's eframe dependency, the guard in `src/main.rs` and the `egui-winit` dependency named only for it. Keep the lock test, which still checks the adapter is built.

### CL-16: a side-menu selected row in a light tone of the accent

- **Part:** craft-ui's side-menu button (`ControlPlace::SideMenu`) and the craft-theme token it would use.
- **Problem:** the selected row's plate is the surface's ink (`text.normal`) at alpha 46, a neutral grey, and never uses the accent. The only built-in switch, making the surface's ink `Ink::Accent`, turns every rail label purple.
- **The look (lead, 2026-12-06):** a light tone of the accent on the selected row, with the strong accent kept for small marks, as FigCraft does. The row is a rounded rectangle with small corners, not a pill, also as FigCraft has it (#386).
- **Corners:** the side-menu place sets no corners of its own; the row takes its variant's. The ghost's are `radius.button`, which the suite's size sets make a pill (`full`).
- **We ask for:** a side-menu selected look built on a light accent token that shows on the rail in both modes (see CL-18), with the control's corners (`radius.control`) on its band and hover plate.
- **Workaround (#375):** in `crates/ui-egui/src/shell/view.rs`:
  - `rail_tone` takes a step of craft-theme's own ramp of the accent seed, `Ramp::from_seed(seed, mode, RampKind::Chromatic)`: step 5 in light mode, step 3 in dark. The seed comes from `AccentSeed` (CL-19).
  - `show_rail_row` reserves a shape slot (`Shape::Noop`) before the row draws, and `paint_rail_row` fills it with the tone, in the row's rect and with its variant's corners. The grey band, painted by the app since #397 as craft-ui's side menu painted it (CL-24), lies over it, so the plate as shown is the band over the tone: `#c1b0d5` in light and `#4b3c59` in dark. The label reaches 9.16:1 and 8.66:1 on it, and the focus ring 4.32:1 and 4.67:1.
  - The focus ring, selected state, role and name are still craft-ui's. Since #397 the label, icon, hover and band are painted by the app as craft-ui's side menu paints them (CL-24). The comment cites CL-16.
  - **Corners (#386):** `RAIL_ROW` is a custom button variant, `retirecraft.rail-row`: the ghost's look with `RadiusStep::Control` and no edge, so the band, the hover plate, the tone and the focus ring all take `radius.control` (3 pt compact, 6 pt comfortable) and no clear edge traces a rim. The tone reads its corners from the same variant, so the two keep one shape. The constant cites CL-16.
  - **The tone assumes standard contrast.** The app has no high-contrast setting yet; if one is wired, gate the tone on it, or check its ratios under high contrast.
- **Undo:** use the side-menu look; then delete the tone from `paint_rail_row`, `rail_tone` and its two step constants, and CL-19's `AccentSeed` if nothing else reads it. Once that look has small corners, set `RAIL_ROW` back to `Variant::GHOST` and delete `rail_row_look`. Undo CL-24 first, or with it.

### CL-17: the accent isn't checked against the hover and selected fills

- **Part:** craft-theme's contrast rules, `RULES` in `theme/src/values.rs`. `ThemeDef::with_accent` holds no rules of its own: it sets the seed and lets the normal pass fit the accent tokens.
- **Problem:** `accent.solid` and `accent.text` are checked only against `CONTROL_BGS` (`surface.panel`, `surface.raised`, `surface.sunken`). `line.focus` is checked only against `FOCUS_BGS`, which adds `surface.background` and `surface.chrome`. Neither list includes `state.hover`, which is also `surface.control` (`Same(state.hover)`), or `state.selected`. The rules are the same in both modes. Light mode passes only because the light purple has room to spare. With the app's purple (#374), in dark mode:
  - `accent.text` is 4.24:1 on the hover and control fill (#626262) and 3.71:1 on `state.selected` (#6b6b6b), short of 4.5;
  - `accent.solid`, which is also `line.focus`, is 2.83:1 and 2.48:1 on those fills, short of 3.
  
  The default theme's blue `accent.text` fails the same pairs by the same margin (4.24 and 3.70). Its `accent.solid` is pinned (#378ef0), and fails worse: 1.83 and 1.60 on these fills, and 2.30 even on the panel.
- **We ask for:**
  1. Add `state.hover` to the fills that `accent.text`, `accent.solid` and `line.focus` are checked against. It covers `surface.control` too.
  2. Separately, check them against `state.selected` where that can be done. craft-theme leaves the selected fills out on purpose (the comment on `MARK_BGS`): no single colour reaches the minimum on both a light panel and Classic's dark selection fill. So this may need a per-theme rule, or a separate on-selected accent token.
- **Workaround:** none.
- **Since #387 (the lead's ruling):** dark-mode content buttons stay flat, because on a filled button (`surface.control`, #626262) the focus ring (`line.focus`, #ce9bff) would be 2.83:1. craft-ui draws a button's ring on its edge, inside the fill (`StyleCx::focus_look`, offset 0), and the app can't move it out. On the flat button the ring lies on the content's surface at 3.57:1. `content_look` in `crates/ui-egui/src/flat.rs` picks the filled look only where the ring reaches 3:1 on `surface.control`, which is light mode in the default theme; its comment cites CL-17.
  - **We also ask for:** a focus ring that can sit outside a control's edge, or a `line.focus` that reaches 3:1 on `surface.control`.
  - **Undo:** use `CONTENT`'s filled look in dark too (always `FILLED` in `content_look`).

### CL-18: the light-mode accent tint barely shows

- **Part:** craft-theme `accent.soft`, step 3 of the accent ramp in light mode.
- **Problem:** with the app's purple it is #f4eaff, about 1.02:1 against the light panel. A toggled control's plate is close to invisible, so its on state reads by its purple edge and icon. In dark mode, `accent.soft` (#35184c) is 1.97:1.
- **The lead's ruling, 2026-12-06:** accept craft-theme's derived tint, and ask craft-libs. The app picks no shade of its own for plates, except the rail (CL-16).
- **We ask for:** a light-mode `accent.soft` from a deeper step, so it shows on the panel, as FigCraft's selected-row tint does.
- **Workaround:** none for plates. CL-4's shape-changing icons carry the state.

### CL-19: craft-ui keeps the resolved accent seed private

- **Part:** craft-ui `Env` (`ui-contract`, `runtime/env/root.rs` and `runtime/env/tokens.rs`).
- **Problem:** the accent seed a root sets with `RootEnv::accent` is kept in `RootEnv.accent` and `TokenInputs.accent`, both `pub(super)` at rev 58cc5b81. A component can read the resolved tokens and the mode from `Env`, but not the seed, so it can't take another step of the accent ramp than the tokens give (CL-16 needs one).
- **We ask for:** the resolved accent seed, or the resolved accent ramp (craft-theme's `Ramps::accent`), readable from `Env`.
- **Workaround (#375):** the app value `AccentSeed` (`crates/ui-egui/src/shell/view.rs`), which `App::root` (`apps/retirecraft/src/app.rs`) sets with the same `ACCENT` it gives `RootEnv::accent`. Both places cite CL-19.
- **Undo:** drop `AccentSeed` and its `root.values.set` in `App::root`, and read the seed (or the ramp) from `Env` in `paint_rail_row`.

### CL-20: a text field filled with `surface.control`

- **Part:** craft-theme's surfaces, and craft-ui's wells (`SurfaceKind::Well`, `StyleCx::text_well`).
- **Problem:** the lead's look (#387) is FigCraft's: one white surface for the rail and the content, with editable fields as a light grey fill on it, and the same convention in dark, with fields a step lighter. In craft-ui a well's fill is always `surface.sunken`, which in `craft.artcraft` is the theme's only white (#ffffff in light; #454545 in dark, darker than the panel). So a white page would make fields the page's own colour, and on any other surface fields are white in light and darker in dark: the opposite of the look.
  - Theme references can't swap them: `settle_references` repeats until values settle, so a page referring to `surface.sunken` while `surface.sunken` refers to `surface.control` ends on the control grey.
  - Pinning colours would be the app picking its own shades (docs/07 C7; the lead's ruling under CL-18).
- **The lead's choice (2026-12-06):** keep `craft.artcraft`, put everything on `surface.chrome` (CL-21), fill the content's buttons with `surface.control` in light mode (CL-22; flat in dark, CL-17), and ask for this.
- **We ask for:** a way for an app (or a theme) to fill wells with `surface.control`, or a page surface lighter than the well fill, so a page can be white with grey fields in light mode and fields a step lighter than the page in dark.
- **Workaround:** none. Fields stay craft-ui's white wells, with their edge (CL-5).
- **Undo:** nothing to remove. When it lands, consider moving the shared surface to the white one.

### CL-21: an app can't choose the shell body's surface or a slot's

- **Part:** craft-ui `ui-shell`: `AppShell` (`shell/app_shell.rs`).
- **Problem:** every slot is a `ShellRegion::chrome` pane, which always paints `surface.chrome` and a divider (`line.divider`) along its inner edge. The body pane takes no surface, so the window's `surface.background` shows under the content, and the content's parts that read the surface under them (`Env::surface`: the scroll fades, list rows) take the background. An app can set neither, and Env overrides carry no colour tokens, so a region can't be given other tokens either. #387 wants the rail, the bars and the content on one surface.
- **We ask for:** a surface setting on the body (and on a slot), and a way to turn a slot's edge rule off.
- **Workaround (#387):** `one_surface` in `crates/ui-egui/src/shell/view.rs` shows the content in a craft-ui `Stack` of `SurfaceKind::Chrome` that fills the body, as `ShellRegion::chrome` does for a slot. The container paints the surface and sets `Env::surface` for everything inside, so the scroll fades and the other parts that read it match. Its comment cites CL-21.
  - The slots' rules still show between the rail, the bars and the content (`line.divider`, 1.28:1 in light and 1.39:1 in dark on the chrome). With one surface they are the only thing that marks where the rail and bars end. The app can't turn them off, and #387 leaves them.
- **Undo:** set the body's surface through craft-ui and show the content directly in `one_surface`'s place.

### CL-22: a filled push button with small corners

- **Part:** craft-ui `ui-widgets` push buttons, and craft-theme's `Emphasis::Filled` look.
- **Problem:** craft-ui's filled neutral push button (`PushButtonLook::Filled`, the `FILLED` variant) takes `radius.button` (`RadiusStep::Button`), which the suite's size sets make a pill (`full`). The lead asked for rounded rectangles, not pills (#346, #386), and a push button has no corners of its own to choose.
- **We ask for:** a filled push button with the control's corners (`radius.control`), or a button-corner setting an app can choose.
- **Workaround (#387):** `CONTENT` in `crates/ui-egui/src/flat.rs` is a custom button variant, `retirecraft.content-button`, with `RadiusStep::Control` (3 pt compact, 6 pt comfortable). `flat::button` and `flat::icon_button` give it to every push button in the content. It shares #386's `CustomVariant` approach for the rail's rows (CL-16). The constant cites CL-22.
  - Its look is `FILLED`'s where the focus ring reaches 3:1 on `surface.control`, and the ghost's elsewhere: filled in light mode and flat in dark in the default theme, by the lead's ruling under CL-17. The small corners hold in both, so a dark button's hover plate is a rounded rectangle too.
  - The warnings panel's Close button and the status bar's figures link stay flat (`flat::GHOST`), and the top bar's buttons are flat in its row of tools (CL-3).
- **Undo:** show content buttons as craft-ui's filled push button once it has small corners, and delete `content_look`.

### CL-23: a centred notice reads its message before its heading

- **Part:** craft-ui `Notice` with `NoticeLayout::Centred` (`ui-widgets`, `notices/notice.rs`, `access`), at rev 58cc5b81.
- **Problem:** the notice's own node is named with the message, and its title is a child heading node under it. A screen reader walking the tree reads the message first and the heading after it, though the heading is drawn above. The other layouts join the title and the message into one name, in that order, with no heading. So no layout or option gives a heading followed by its message. RetireCraft's "What the plan still needs" empty state shows it (#392).
- **We ask for:** the centred layout's heading before its message in the tree: the title as the first child, then the message as a label of its own, or another order that reads heading first.
- **Workaround:** none.

### CL-24: the side-menu row's type role and height can't be set

- **Part:** craft-ui's `Button` in `ControlPlace::SideMenu` (`ui-widgets`, `buttons/button.rs`, `Button::style`).
- **Problem:** a side-menu row sets its name in the large body role (`TypeRole::BodyLarge`: 15 pt compact, 16 pt comfortable) and pads it `space.pad.segment` above and below, so with the large icon it stands 40 px high in the compact size set (50 comfortable). Both are set after the variant and the place, and nothing an app can set changes them: a custom variant carries colours and corners only, `ThemeScope` changes the theme, mode, contrast and density but not the type or space tokens, and `AppSizes` would change `body_large` and `pad.segment` everywhere in the app. No type role is 13 pt at regular weight either: `title` is 13 pt (14 comfortable) but semibold. The lead wants the rail's names at 13 pt in rows about 32 px high, as FigCraft has them (#397). Drawing the row's face in the app has costs of its own: the app's name is laid out without craft-ui's bidi handling, elision or tooltip, so the app cuts the name at its end in every direction, and gives a cut name its tooltip itself.
- **We ask for:** a type role and a row height the side menu takes from the app, for example a side-menu look value with a `TypeStyle` (or a role and a weight) and a height token; or a side-menu place whose row is a list row's height (`size.row.*`) in the body or title size.
- **Workaround (#397):** in `crates/ui-egui/src/shell/view.rs`:
  - Each rail row is a plain craft-ui `Button` (no `ControlPlace::SideMenu`) with its name as its label but painted empty (`painted(Label::Empty)`), no icon, the `RAIL_ROW` variant with no fill in any state, `Sizing::Fill` and the side menu's least width (`LeastWidth::SideMenu`: 200 px compact, 250 comfortable). It sits in a `Row` whose line is `size.bar.tab_large` high (32 px compact, 38 comfortable), so the row is that high. A bar's large tab is used because it is the theme's 32 px control height, FigCraft's row height; no rail or row token gives it (`size.rail.button` is 30 px, `size.row.menu` 24). The button keeps the row's role, name, description, selected and enabled state, focus ring, activation and command.
  - `paint_rail_row` paints the face as craft-ui's side menu does: the icon at `size.icon.lg` set in by `space.pad.roomy`; the name a section gap (`space.gap.section`) after it, in `typography.title.size` (13 pt compact, 14 comfortable) in the regular face; Preferences' chord after the name in the caption size and the variant's muted ink, dropped before the name is cut; the rail's ink, at alpha 110 while disabled; the band of the open row and of a press (ink at alpha 46) and under the pointer (alpha 26); and CL-16's tone under the open row's band. The three alphas copy craft-ui's private side-menu constants.
  - The buttons paint no name, so they measure only the side menu's least width. `rail()` makes the rail as wide as its widest face as well (`rail_widest`, from `rail_face_width`: the padding, icon, gaps, name and Preferences' chord, laid out as `paint_rail_row` lays them out), so a long name or a large text size widens the rail as craft-ui's rows did. Where the window is too narrow and a name is cut, `show_rail_row` gives the button the whole name as its tooltip.
  - The comments on `show_rail_row` and `RAIL_ROW` cite CL-24.
- **Undo:** set the role and height through craft-ui; then show the rows as buttons with their icon in `ControlPlace::SideMenu` again (`Sizing::FillWidth`, `HAlign::Start`, Preferences with `ButtonChord::Trailing` and `room_for` its name and chord), and delete `RailRow`'s painting (`paint_rail_row` but CL-16's tone), `rail_widest`, `rail_face_width` and the rail-width term that uses them, the tooltip of a cut name, the `Row` around each row, the three alpha constants, and the clear fill in `rail_row_look`.

### CL-25: no data ramp in the accent's hue

- **Part:** craft-theme's data colours (`ColorTokens::data`, `tokens/color.rs`).
- **Problem:** the data tokens are eight categorical series (`data.series`), the first a red in `craft.artcraft`. The lead asked for the Results screens' net worth fan and the "Simulated paths that last" bar in purple tones that match the app's accent (#411), with the strong accent on small marks and light tints on large areas (#359). craft-theme has no ramp of chart colours in the accent's hue, and the accent family (`accent.*`) is made for controls, so it gives no tint fit for a chart's fill.
- **We ask for:** an accent-based data ramp, derived from the accent seed in light and dark: a mark tone that holds 3:1 against the surfaces (the seed itself where it can), and a few lighter fill tones that leave it 3:1 over them.
- **Workaround (#411):** `retirecraft-charts` has a `Palette` choice. `Palette::Accent` (`accent_tones` in `crates/charts/src/style.rs`, used by `FanColours::on_surface_in` and `ChartStyle::on_surface_in`) takes the marks from `accent.strong`, else the lighter `accent.solid`, `accent.border`, `accent.on_soft` and `accent.text` where the strong one falls short of 3:1 (dark mode), and fades the chosen tone for the fills. Only the fan and the gauge in `crates/ui-egui/src/overview.rs` opt in; every other chart keeps `Palette::Data`. `accent_tones` cites CL-25.
  - The colours are picked on the surface the chart is drawn on, read from the env (`page_surface` in `crates/ui-egui/src/overview.rs`): since #403 the content's chrome (CL-21), not the window's background.
  - With the app's purple in the default theme, on that chrome surface: light mode (#f0f0f0) puts the strong #7409b1 on the edges and median, 7.63:1 on the surface and at least 3.29 over the fan's fills and 3.48 over the gauge's. In dark mode (#535353) the strong accent (#9260bf) is 1.70:1, so both charts take `accent.text` (#e5ceff), 5.35:1 on the surface and at least 3.16 over the fan's fills and 3.25 over the gauge's.
- **Undo:** make `Palette::Accent` take craft-theme's accent data ramp, and delete `accent_tones` and the minimum-fill search (`ACCENT_MIN_BAND_OPACITY` in `fan.rs`, `ACCENT_MIN_FILL_OPACITY` in `style.rs`).

### CL-26: a row's trailing parts are drawn in the reverse of their focus order

- **Part:** craft-ui `ListRow::trailing_part` (`ui-widgets`, `list/row/placement.rs`, where the trailing items are placed `from_end`), with the roving focus of `behavior`, `nav/step.rs` (`linear`), at rev 58cc5b81.
- **Problem:** a row's trailing parts are placed from the row's end edge, the first added nearest the end, but the roving focus walks them in the order they were added. So the parts read one way on screen and the other way to the keyboard and a screen reader (WCAG 2.4.3, focus order). Start's household rows show it (#390): the parts are added Rename, Duplicate, Delete, and drawn Delete, Duplicate, Rename from left to right.
- **We ask for:** trailing parts drawn in the order they are added, reading from the start edge, or a focus order that follows where they are drawn.
- **Workaround:** none. The parts are added Rename, Duplicate, Delete, so the keyboard and the accessibility tree have that order; the screen shows it reversed.
- **Undo:** none needed if craft-ui draws the parts in their added order; if it changes the focus order instead, reverse `MANAGE` in `crates/ui-egui/src/shell/view.rs` so both read Rename, Duplicate, Delete.

### CL-27: a heading can't take the focus

- **Part:** craft-ui's focus system (`focus::request`) and `Text`, at the pinned rev.
- **Problem:** when a form moves to its next step, the focus should move to the step's heading, so a screen reader says where the user is and Tab goes on to the step's first field (standards/accessibility.md, #391). craft-ui's `Text` takes no focus, and a focus requested for a component that has no Tab stop is dropped on the next frame, so the focus falls back to the window and the next Tab starts again at the top of the screen.
- **We ask for:** a heading (or `Text` with a heading role, CL-13) that the focus can be moved to by the app and holds until the user moves it, without being a Tab stop of its own.
- **Workaround (#391):** `step_heading` in `crates/ui-egui/src/shell/create_view.rs` draws the heading as `Text` whose own AccessKit node is hidden, and over the same place an egui widget of the app's own (`ui.interact`) that carries the Heading role, its name and its level. It senses the focus (`Sense::focusable_noninteractive`) only while it holds the focus or is about to take it, so it is never a Tab stop. Its comment cites CL-27.
  - `outline::screen_heading` does the same for a screen's heading, which takes the focus when a created household lands on Income. It asks again in each frame until it has the focus, for ten frames at most, and asks for each next frame, since a window at rest draws none. In the test window it takes the focus; in the running app (#420 review) egui's focus stays empty through every request and the window keeps the focus, while the step heading inside the form's `Stack` does take it. Why is not yet known; a craft-ui focusable heading would settle it.
  - Neither widget is a craft-ui component, so craft-ui's scroll owner does not bring it into view as it does a focused component, and egui's `scroll_to_me` does not reach craft-ui's scroll area. The Create form puts an empty `Lazy` child at its top and sets `reveal` on it when the step heading takes the focus, so the area glides to the top.
- **Undo:** draw the step and screen headings as craft-ui's focusable heading, request the focus for them, and delete the overlay widgets, the retries and the empty `Lazy` at the form's top.

### CL-28: a month field shows and takes only ISO

- **Part:** craft-ui `DatePicker` and its text codec `DateCodec` (`ui-widgets`, `pickers/date/codec.rs`, `pickers/date.rs`), at rev 58cc5b81.
- **Problem:** the codec writes a day-precision value as the region's short date (`21/09/1970` for en-GB, `9/21/70` for en-US) and reads the region's short or medium numeric date back, so a day field follows the user's region. A month- or year-precision value is written as ISO only (`2035-09`, `2035`) and read as ISO only, and `DatePicker` takes no codec or format option. So every month field in RetireCraft (plan start, retirement month, balance and value months, event months, a loan's end, and the rest) shows `2035-09` to a UK user, who writes `09/2035`, and refuses `09/2035` when typed. The calendar popover's month names already follow the region (`year_month`, `local_year_month`), so the field and its own popover disagree. The lead raised it (#425).
- **We ask for:** month (and year) values written in the region's numeric month-and-year form (`09/2035` for en-GB, `9/2035` for en-US), from a numeric `yM` form added to `craft_i18n::DateFormat`, which today has only the long form `year_month` uses,, and read in that form as well as ISO, at the precisions the picker offers and inside its bounds. The field's sizing sample (`SAMPLE`) would then measure the region's form. If a region form isn't wanted by default, an option on `DatePicker` to choose it, or to supply the codec, would do.
- **Workaround:** none. Asking for a day the value doesn't have, or drawing an app month field without craft's calendar (AGENTS rule 9), would both be worse. Text the app writes itself already follows the region (`format::month_text`, "September 2035").
- **Undo:** nothing to delete. After the `rev` move, check the month fields' screenshots and the tests that type a month (`2035-09` must still be accepted), and remove the gap entry `docs/gaps.d/425-month-field-format.md`.

### CL-29: a grid's fill columns never stack for a panel that fills them, and its cells keep their own heights

- **Part:** craft-ui `Grid` with `GridFit::Stack` (`ui-contract`, `layout/body.rs`, `run_grid`), at rev 58cc5b81.
- **Problem:** a grid stacks its cells only when the sum of its columns' least widths does not fit. A cell that fills its column, as a bordered panel does, has a least width of its longest word, and `Stack::least_width` applies only to a stack sized from its content. So Start's two short panels (#424) narrowed side by side to a word's width in a narrow window rather than going one under the other.
- **Problem 2:** a cell shorter than its row stands at the row's top or middle (`CellAlign`), at its own height. Panels side by side should be as high as each other, so their edges line up (#424), and no cell can fill its row's height.
- **We ask for:** a least width for a `Fill` column (or a cell), from a size role, below which the grid stacks; and a `CellAlign` that stretches a cell to its row's height.
- **Workaround (#424):** `start` in `crates/ui-egui/src/shell/view.rs` shows the two panels in the grid while the room holds two of `size.dialog.least` and a section gap, and one under the other in the page's stack otherwise. Side by side, each panel's content height is measured (`Panel::show_measured`), the taller is kept in egui's memory, and the next pass gives both that height (`Panel::least_height`, a `Row` that high whose panel fills its line), drawing again when it changes. Stacked, each keeps its own height.
- **Undo:** give the columns the least width and the cells the stretch, show the panels in the grid always, and delete the kept height, `Panel::least_height` and `Panel::show_measured`.

### CL-30: no icon on an accent tile

- **Part:** craft-ui `ui-widgets` display parts (`Icon`, `Badge`), at rev 58cc5b81.
- **Problem:** a home screen's panels carry an icon on a small square of the strong accent, as the lead asked for Start (#424, #359). craft-ui's `Icon` draws the icon alone, and nothing draws it on a filled tile.
- **We ask for:** an icon tile: an icon on `accent.strong` in `text.on_strong`, at a thumbnail size, with control corners, as decoration.
- **Workaround (#424):** `tile` in `crates/ui-egui/src/panel.rs` allocates a `size.thumb.md` square, fills it with `accent.strong` at `radius.control` and paints the icon at `size.icon.lg` in `text.on_strong` with craft-ui's `paint_icon`. It has no node; the panel's title beside it names the panel.
- **Undo:** show craft-ui's tile in its place and delete `tile`.

### CL-31: no icon that shows a person

- **Part:** craft-ui `ui-contract` icons (`icons/icons.toml`), at rev 58cc5b81.
- **Problem:** the icon set has no icon that shows a person. The Create form's People and Dependants panels (#427) need a mark for one or two people and for a child.
- **We ask for:** `person`, `people` and `child` icons.
- **Workaround (#427):** the People step's panel uses `star` and the Dependants step's uses `sun` (`PEOPLE_ICON` and `DEPENDANTS_ICON` in `crates/ui-egui/src/shell/create_view.rs`), as stand-ins the lead accepted for now.
- **Undo:** switch `PEOPLE_ICON` to `person` or `people` and `DEPENDANTS_ICON` to `child`, and drop `star` and `sun` from the icon names in `apps/retirecraft/tests/it/i18n_scan.rs` if nothing else uses them.

### CL-32: a trailing part can't take the focus

- **Part:** craft-ui `ListRow::trailing_part` (`ui-widgets`, `list/row`), with the roving focus of `behavior`, at rev 58cc5b81.
- **Problem:** a row's trailing parts report a press as `RowEvent::Trailing { part }`, but give the app no `egui::Id` for the part and no way to ask for the focus on it. A task opened from a trailing part (Households' "Change <household>", #457) closes back to the list, and the style guide asks for the focus to go back to the control that opened it (docs/ui-style-guide.md §4; WCAG 2.4.3, focus order). The app can only put it on the row.
- **We ask for:** the `Id` of each trailing part drawn, in the row's output, or a `FocusRequest` that names a row and one of its parts.
- **Workaround (#457):** when the task closes, the focus goes back to the open household's row on Start (`keep.focus_list` in `crates/ui-egui/src/shell/view.rs`). The Change part is one arrow key away from it. A sample with no row gives the focus back to its own "Change <household>" button.
- **Undo:** give the focus to the Change part's id when the task closes, in place of the row.

### CL-33: an empty date field's calendar opens only on today

- **Part:** craft-ui `DatePicker` and its popover (`ui-widgets`, `pickers/date.rs`, `pickers/date/popover.rs`, `pickers/date/calendar.rs`), at rev 58cc5b81.
- **Problem:** the calendar opens on the value's page, else today's (`DatePicker::today`, else `RootEnv::today`), else January 1970 (`CalendarView::open`). The page it then shows is kept in the popover's private memory (`Followed`). So an app can't open an empty field's calendar anywhere else. A retirement month is usually decades away, and the lead asked for its calendar to open near the person's retirement (#470). Setting `today` to that month would ring the wrong day and make the Today link pick it.
- **We ask for:** a prop on `DatePicker`, such as `opens_at(PickedDate)`, for the page an empty field's calendar opens on. It would neither set the value nor change today: the field stays empty until a month is picked, and today keeps its ring and its link.
- **Workaround:** none. An empty retirement month's calendar opens on today, which the window now sets (#470). `docs/gaps.d/470-retirement-calendar-page.md` tracks it.
- **Undo:** give the retirement month fields (Create step 4, and Plans' retirement dates) the month to open on, and remove the gap entry. Which month that is also needs a pack to name its retirement-like milestone, a contract change that entry describes.

### CL-34: craft-i18n gives no list of the regions it can format, with their names

- **Part:** craft-i18n `Region` (`crates/i18n/src/region.rs`), at rev 58cc5b8.
- **Problem:** `Region` is made from a tag (`Region::from_tag`, `Region::from_setting`, `Region::system`), and nothing public lists the regions craft-i18n can format or names them. Its number data is a private blob (`data/numbers.postcard`), and its locale tables (`data/locales.rs`) are crate-private. #563 asked Preferences to offer the region as a list of regions by name ("Follow the system (United Kingdom)", "United Kingdom", "United States", …), and few users know a locale tag. The app could build a list from ICU data itself, but that would be an app copy of what belongs in craft-i18n (AGENTS rule 9).
- **We ask for:** a public list of the regions craft-i18n can format, each with its tag, a display name in a given language, and whether it is the system's region.
- **Workaround (#563):** the Region box on Preferences still takes a tag, with clearer help ("A region code such as en-GB or en-US, or auto to follow the system (…)"), and applies when Enter is pressed or the box loses the focus (`language_and_region` in `crates/ui-egui/src/screens/settings_view.rs`). `docs/gaps.d/563-region-list.md` tracks it.
- **Undo:** replace the box with a list of the regions by name, "Follow the system (…)" first, and "Other…", which still takes a tag; remove the gap entry.

### CL-38: no key-figure card

- **Part:** craft-ui `ui-widgets` display parts (`Text`, `Badge`, `Picture`), at rev 58cc5b8.
- **Problem:** the results screens open on a row of key figures, each a large figure with a short label over it and one line under it (#561, #639, #640, #641). craft-ui has a framed container (`GroupBox`, with the heading-level gap of CL-1) and text roles, but nothing that makes one accessible group named by the label, the figure and the line together, whose parts a screen reader skips, and that lines up equal-height cards in a row.
- **We ask for:** a key-figure card: a label, a large figure and a line, drawn as one group whose accessible name starts with the label and carries the figure and the line, with a row that shares the width and the height of its tallest card. Sizes, gaps and colours from tokens; no colour that says good or bad.
- **Workaround (#561):** `KeyFigure` and `key_figures` in `crates/ui-egui/src/tile.rs`, on `Panel::untitled().named(..)`: the three texts are `Text` in the label, display and body roles, each left out of the tree with `set_hidden`, and the row is a `Grid` of fill columns whose row heights are kept between passes, as `tile_grid` does.
- **Undo:** show craft-ui's card in `key_figures` and delete `tile.rs`; keep `Panel::named` only if something else uses it.

## Smaller notes

These don't need their own entries, but the lead may want to mention them:
- **Solarized dark.** Its text tokens are below 4.5:1 on its panel surface. `crates/charts/tests/it/fan.rs` (`TEXT_TOKEN_LIMITS`) allows for this and notes it was reported to craft-theme. It isn't the default theme.
- **No shared escape table.** craft-libs ships no RFC-0015 escape table, so the CLI keeps its own (`apps/retirecraft-cli/tests/it/escape.rs`).

## Other upstreams

These aren't craft-libs, but they have the same shape: we can't fix them in this repository, and the lead raises them.

| Where | Problem | Workaround | Record |
|---|---|---|---|
| storytold/egui | The fork takes `accesskit_winit` with default features, which bring a Wayland crate built from LGPL protocol files (AGENTS rule 26). So Linux has no screen-reader tree. | The `accesskit` feature is on for Windows and macOS only. | #319, `docs/gaps.d/319-linux-at-spi.md` |
| storytold/egui (egui-wgpu), or ours | About one in 30 screenshot runs of the dark Timeline panicked: "Failed to create staging buffer". Not yet traced. | None | #308 |
| AccessKit | Its Windows adapter sets a heading's level, but not the property Narrator and NVDA use to move by heading. | None | #316 |

## Resolved

None yet.
