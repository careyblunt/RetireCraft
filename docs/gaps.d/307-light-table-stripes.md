---
issue: 307
title: A striped table shows no stripes in light mode
headless: no. Only the desktop window draws tables; the CLI and the MCP server print rows as text.
---

craft-ui tints every second row of a striped table with craft-theme's `state.stripe`, which is `state.hover` at 25 % (`theme/src/values.rs`: `StateStripe => Faded(StateHover, 0x40)`). In the suite default theme, `craft.artcraft`, compact size, light mode's `state.hover` is the same grey as `surface.background`, where RetireCraft's tables sit:

| Mode | `surface.background` | `state.hover` | `state.stripe` |
|---|---|---|---|
| Light | #e2e2e2 | #e2e2e2 | #e2e2e2 at 25 % |
| Dark | #424242 | #626262 | #626262 at 25 % |

So a light stripe is the background over itself, and only dark mode shows stripes. The same token is the row's hover tint, which in light mode does not show either. The fix belongs in craft-theme (no colour literals here, docs/07 §11.7 C7); the lead raises it with craft-libs.
