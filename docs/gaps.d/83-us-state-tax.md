---
issue: 83
title: US pack state tax, part 1: what the state line leaves out
headless: yes. The CLI and MCP results carry the same state tax lines and warnings, and read the same scenario rate and person fact.
---

- Pennsylvania, Illinois, Georgia, North Carolina, New Jersey and Virginia are not computed until part 2 of #83; a plan in one raises `us.state_tax_not_computed`, which names it.
- The government pension fact is per person, so a person with a government and a private defined benefit pension has all of it treated as government (us.md §10). Per-stream precision needs a contract-change issue for stream pack facts.
- One user-entered rate serves every state taxed at the user's rate in a plan (`us.state_rate_shared_by_states`).
- Part-year residence and local income taxes are not modelled (us.md §17.2).
- Washington: a federal loss carried in by a household moving into the state is netted against its gains, although RCW 82.87.040(3) disallows it. This is part-year residence (us.md §17.2).
- Year-to-date pensions all go into New York's $20,000 exclusion for the person, including government pensions and amounts received before age 59½.
