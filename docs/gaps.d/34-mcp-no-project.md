---
issue: 34
title: The MCP server does not offer `project` yet
headless: yes. This gap is in the headless interface itself: an agent can't project a scenario through MCP, though the CLI can.
---

`retirecraft-cli mcp` still lists no tools. `project` is in the ops registry and the CLI runs it, but serving it over MCP needs a data folder inside the automation read root and changes to the MCP tests, so it stays out of M1 (Orchestrator ruling on #34). Until it is served, an agent projects a scenario with `retirecraft-cli project --json`.
