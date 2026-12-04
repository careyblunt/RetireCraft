---
issue: 160
title: No operation lists a pack's regions, so a move between regions is typed as a code
headless: yes. The CLI and MCP have the same gap: `set_moves` takes a region code, and only a refusal (`unknown_region`) says a code is not the pack's.
---

- The Scenarios view's move form asks for the region's code as text, and says so beside the field, with the household's own region as an example. A code the pack does not know is refused when the move is added.
- Closing the gap needs an ops result that lists a pack's regions with their names (a contract change under R22), for example a `regions` list in `list_kinds` or an operation of its own.
