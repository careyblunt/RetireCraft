---
issue: 160
title: The move form asks for a region's code, not its name
headless: no gap since #401. `describe_pack` lists a pack's regions, each with its id and the English name the interface translates (`label_key`), from retirecraft-cli (`describe-pack`) and over MCP, so a caller can choose the code by name before `set_moves`.
---

- The Scenarios view's move form asks for the region's code as text, and says so beside the field, with the household's own region as an example. A code the pack does not know is refused when the move is added.
- Closing the gap needs the form to offer the regions `describe_pack` gives, by their translated names.
