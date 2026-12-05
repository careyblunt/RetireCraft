---
issue: 305
title: Money fields are text fields, without arrow-key steps, and the Projection form's money fields are not yet among them
headless: yes. The CLI and MCP take amounts as numbers, so none of this applies there.
---

- craft-libs `NumberField` (at the pinned rev) writes its number only through `NumberCodec`, which has no grouping and no currency symbol, and takes no formatter of its own. Money fields are therefore a `TextField` over `retirecraft-money` (`fields::money_field_at`), and lose what a number field has: Up and Down no longer step the amount by one unit, there is no drag to scrub it, and the role is a text input rather than a spin button. A formatter hook or a currency unit kind on `NumberField` would let money fields be number fields again.
- The Projection screen's pack scenario form (`projection.rs`, `field_control`) still draws a `NumberField` for a field of kind `money`: it keeps its own per-field number state for the runs in flight, not the screens' `Buffers`. No pack's scenario fields are money today (UK: a choice and a text; US: a choice and a rate), so no user sees it; a pack that adds one needs the form moved onto `number_field` first.
