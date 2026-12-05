---
issue: 162
title: No "currency display" setting beyond the household's currency
headless: yes. Nothing to reach: the CLI and MCP write amounts in the household's currency, and `--json` and MCP output carry plain numbers with the ISO code, so no display choice exists anywhere yet.
---

docs/07 §11.2 lists "currency display" on the Settings screen, and §11.7 C6 speaks of "the user's currency display setting". docs/07 describes no such setting beyond the household's own currency, which §12.1 makes per household and which no operation changes after `create_household`. So the Settings screen shows the open household's currency, read-only, with an amount written for the region in use, and offers no display choice.

A display choice, such as a symbol or the ISO code, or whole units or minor units, needs a line in docs/07 §12.1 or §12.4 first: what it decides, whether it is an app setting in `config.toml` or a household's, and how `retirecraft-money`'s styles follow it. The gap closes when that is decided and the screen offers it.
