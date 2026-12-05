---
issue: 304
title: A text field's edge is below 3:1 against the panel in both modes
headless: no. Only the desktop window draws fields; the CLI and the MCP server have none.
---

A text field's edge at rest is craft-theme's `line.control_edge`, drawn by craft-ui (`StyleCx::text_well`); RetireCraft sets no colours of its own and uses the suite default theme, `craft.artcraft`. Against the surfaces a field sits on, that edge is below the 3:1 the accessibility standard asks of a control (WCAG 1.4.11):

| Mode | `line.control_edge` | vs `surface.panel` | vs `surface.background` | vs `surface.sunken` (the field's fill) |
|---|---|---|---|---|
| Dark | #686868 | 1.38 (#535353) | 1.80 (#424242) | 1.72 (#454545) |
| Light | #bababa | 1.70 (#f0f0f0) | 1.50 (#e2e2e2) | 1.94 (#ffffff) |

The high-contrast token dumps keep the same `control_edge` and the same surfaces, so high contrast does not lift it. The fix belongs in craft-theme, not here (no colour literals, docs/07 §11.7 C7); the lead raises it with craft-libs.
