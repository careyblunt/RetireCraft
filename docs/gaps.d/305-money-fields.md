---
issue: 305
title: Money fields are text fields, without arrow-key steps
headless: yes. The CLI and MCP take amounts as numbers, so none of this applies there.
---

- craft-libs `NumberField` (at the pinned rev) writes its number only through `NumberCodec`, which has no grouping and no currency symbol, and takes no formatter of its own (craft-libs CL-8). The Projection screen's pack form uses the same money field (#327). Money fields are therefore a `TextField` over `retirecraft-money` (`fields::money_field_at`), and lose what a number field has: Up and Down no longer step the amount by one unit, there is no drag to scrub it, and the role is a text input rather than a spin button. A formatter hook or a currency unit kind on `NumberField` would let money fields be number fields again.
