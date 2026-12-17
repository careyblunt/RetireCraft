---
issue: 158
title: What the event editor can't change yet
headless: yes. Every item below can be changed through ops from retirecraft-cli and over MCP, by sending the whole event to `add_event` or `update_event`. Only the screen lacks the controls.
---

- A plan's change to a shared event (its override) can't make the event a single moment ("no end"), because the core's override type has no way to say so (docs/07 §5.9): its end is either replaced by another end or left alone. This is a limit of the core type, not the screen, and changing it is a contract change (R22). The task "Change a shared event in this plan" offers only an end after months or at a point there, and says so beside it. Making the event the plan's own does it.
- Annuity purchases are edited in a small form on the Income screen, not in the event editor.
- Months are shown and typed as `YYYY-MM`, not in the locale's own form.
