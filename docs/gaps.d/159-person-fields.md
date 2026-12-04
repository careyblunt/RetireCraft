---
issue: 203
title: The pack's person facts are not offered through ops
headless: no. No operation lists the pack's person fields (`Jurisdiction::person_fields`), so neither the GUI nor the CLI nor MCP can build a form for them or label them. `update_person` writes a person's `pack` whole, so a caller who already knows the fields can set them.
---

- docs/07 §11.3 builds per-person forms from the pack's `FieldSet`. `list_kinds` gives the account and entitlement kinds and the property fields, but not the person fields. Adding them is a change to an ops result schema (R22), so it waits for the contract-change issue #203.
- Until then the Income screen says beside each person that the pack's own facts about them can't be shown or changed there. For the UK pack those are the allowances already used, the lifetime allowance used before April 2024 and the first flexible withdrawal.
- Whether someone is a Scottish taxpayer is not a person fact: the UK pack reads it from the household's region and its moves.
