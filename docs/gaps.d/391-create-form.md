---
issue: 391
title: After a household is created, its dependants can't be added or removed in the app
headless: no. `add_dependant`, `update_dependant` and `remove_dependant` are operations, so the CLI and MCP can change them; the gap is in the desktop app.
---

The Create form (#391) takes dependants, and Income can add and remove a person afterwards, but no screen adds, changes or removes a dependant once the household exists. A person field of a pack that names another person (the UK's `marriage_allowance_from`) is typed as that person's id, as the pack describes it as text. The form lists the people's ids beside the plan's rules, and its error lists them when the field names nobody; a picker needs the pack to describe the field as naming a person.
