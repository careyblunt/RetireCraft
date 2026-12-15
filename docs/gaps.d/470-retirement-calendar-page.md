---
issue: 470
title: An empty retirement month's calendar opens on today, not near the person's retirement
headless: yes. The CLI and MCP have no calendar; `list_milestones` already gives each person's dated milestones.
---

- On Create step 4 and in Plans' retirement dates, an empty retirement month's calendar opens on today's page, so a person retiring decades from now pages forward to reach it. #470 asked for it to open on the month the person reaches the pack's state pension age, or else on the plan's start month. Opening there would not fill the field.
- Two things are missing:
  - **craft-libs CL-33.** `DatePicker` opens an empty field's calendar only on today; it has no way to open on another month. Setting its `today` to that month would ring the wrong day and make Today pick it, so the app doesn't. Until CL-33, neither the milestone month nor the plan's start month can be used.
  - **A contract change (R22).** Nothing in a milestone says which one is retirement-like. `Milestone` in `crates/core/src/juris.rs` has `who`, `code`, `when`, `label`, `citation` and `changes`, and `list_milestones` gives the same. The interface can't pick the UK's `uk.state_pension_age` by its code (P2), nor use an age of its own (law is data). It needs a country-neutral role on `Milestone`, for example `role: Option<MilestoneRole>` with `MilestoneRole::PublicPensionAge`, set by each pack on the milestone it cites for its public pension age. `list_milestones` would then give it as `"role": "public_pension_age"` or `null`, and its schema description would say so.
