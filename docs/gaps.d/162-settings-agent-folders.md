---
issue: 162
title: The Settings screen can't choose the agents' folders, and the window lets no agent in
headless: yes. An agent reaches RetireCraft through `retirecraft-cli mcp`, whose read and write folders are given with `--automation-read-root` and `--automation-write-root` each time the server starts (§9.4, R11). Only the window has no control for them.
---

docs/07 §11.2 lists "agents (craft-automation folders)" on the Settings screen. Nothing reads such a setting yet: the MCP server takes its folders from its flags only, and the window runs no agent link of its own. A folder setting saved in `config.toml` would therefore change nothing, so the screen does not offer one (rule 15). Its AI agents panel says in one line that an agent reaches the app through its MCP server, limited to folders the user names; its fold "How to connect an agent" gives the command and says the folders are given each time the server starts, not there (#563).

Closing the gap needs a decision first: either the MCP server reads saved folders when its flags are left out, which changes what §9.4 and R11 say, or the window gets an agent link (craft-automation's agents feature) whose folders the screen sets.

The Settings screen is reached from the rail's Preferences (or Ctrl+,), which waits for an open household like every destination. Language, region and theme can't be changed from Start with no household open.
