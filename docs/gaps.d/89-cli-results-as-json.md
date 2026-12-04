---
issue: 89
title: Only `project` prints a table; every other operation prints JSON
headless: yes. The operations and their JSON are complete; this gap is how a person reads them.
---

`explain-year`, `monte-carlo`, `compare` and the other subcommands print the operation's result as JSON, with or without `--json`, so a person reads JSON where `project` gives a table in the user's language. The tables arrive with the CLI's translation catalogue (`docs/gaps.d/34-cli-table-english.md`).
