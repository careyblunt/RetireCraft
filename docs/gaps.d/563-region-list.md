---
issue: 563
title: The region is typed as a tag, not chosen from a list of regions by name
headless: yes. The CLI and MCP take no region setting; the window's region is in `config.toml` and `RETIRECRAFT_REGION`, which take a tag.
---

- #563 asked for Preferences to offer the region as a list of regions by name, "Follow the system (…)" first and "Other…" last, applied as soon as one is chosen.
- craft-i18n gives no list of the regions it can format, with their names: `Region` takes a tag and nothing lists the tags its number data covers or names them. Building the list in the app would copy what belongs in craft-i18n (AGENTS.md rule 9).
- Until craft-libs CL-34 is resolved, the region stays a box that takes a tag such as en-GB or `auto`. Its help line gives two tags and the system's, and it applies when Enter is pressed or the box loses the focus.
- Closing the gap: replace the box with the list and "Other…", which still takes a tag, as CL-34's entry says.
