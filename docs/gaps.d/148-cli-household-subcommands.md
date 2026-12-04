---
issue: 148
title: The household operations have no subcommand group in the CLI
headless: yes. `retirecraft-cli call <op> --args '<json>'` runs each of them, and the MCP server has each as a tool.
---

docs/07 §9.3 says the subcommands mirror the catalogue's groups. The Households group (#148) is reached through `call` only: there is no `retirecraft-cli household list|create|rename|…` yet. Adding the group changes nothing in the operations.
