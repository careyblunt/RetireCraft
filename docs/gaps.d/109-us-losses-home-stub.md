---
issue: 109
title: US pack gaps left by losses, the main-home exclusion and year-to-date facts
headless: yes. The CLI and MCP results carry the same warnings and read the same person and property facts.
---

- A capital-loss carry-forward from before the plan starts cannot be entered; us.md §13.1 names no fact for it.
- The §121 ownership and use tests are one answer for all owners of a property (the schema has no per-person fields); a spouse who is not an owner is assumed to share the owner's use.
- The step-up of a deceased owner's share of a property cannot be applied: the seam cannot reset a property's basis. A death raises `us.property_basis_not_stepped_up`.
- Year-to-date facts need everyone in the household to give them, and employer contributions to date are not asked for. A refund when tax paid is above the year's tax is not modelled.
