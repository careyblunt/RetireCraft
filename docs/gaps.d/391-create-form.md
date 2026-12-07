---
issue: 391
title: After a household is created, its dependants can't be added or removed in the app
headless: no. `add_dependant`, `update_dependant` and `remove_dependant` are operations, so the CLI and MCP can change them; the gap is in the desktop app.
---

The Create form (#391) takes dependants, and Income can add and remove a person afterwards, but no screen adds, changes or removes a dependant once the household exists. A person field of a pack that names another person (the UK's `marriage_allowance_from`) is typed as that person's id, as the pack describes it as text; the form's error lists the ids when it names nobody.
