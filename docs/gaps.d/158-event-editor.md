---
issue: 158
title: What the event editor can't change yet
headless: yes. Every item below can be changed through ops from retirecraft-cli and over MCP, by sending the whole event to `add_event` or `update_event`. Only the screen lacks the controls.
---

- A new event has at most one effect: spending or income each year, one payment out or one amount in. An existing event's effects are each shown in words, and the amount of a yearly flow or a one-off amount can be changed; adding or removing an effect, and every other field of an effect, are not on the screen. The screen says so beside them.
- A yearly amount the form adds grows with inflation and counts as essential spending, with no counterparty. The form says so beside it.
- Scaling a stream or a contribution, an overpayment, a sale and a purchase can be read on the screen but not added or changed there.
- Income in the new event form is one of a few kinds (pay from work, rent, free of tax; for an amount in, an inheritance or gift too), not every character the core knows.
- A scenario's override can't make a shared event a single moment ("no end"), because the core's override type has no way to say so (docs/07 §5.9): its end is either replaced by another end or left alone. This is a limit of the core type, not the screen, and changing it is a contract change (R22). The editor offers only an end after months or at a point there. Making the event the scenario's own does it.
- Annuity purchases are edited in a small form on the Income screen, not in the event editor.
- Months are shown and typed as `YYYY-MM`, not in the locale's own form.
