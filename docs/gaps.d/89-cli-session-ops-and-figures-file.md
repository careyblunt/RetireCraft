---
issue: 89
title: `undo`, `redo` and `save` have no subcommand, and `figures check` takes a pack, not a file
headless: yes. `call undo`, `call redo` and `call save` run them; `figures check --pack <id>` checks the user's figures files for a pack.
---

Each CLI run is its own session, so there is no earlier change in it to `undo` or `redo`: the two answer `nothing_to_undo` and `nothing_to_redo` through `call`, and have no subcommand. `save` has none because a run saves what it changed before it ends. docs/07 §9.3 shows `retirecraft-cli figures check file.yaml`, but `check_figures` takes a `pack` or a `household`, not a file, so `figures check` takes `--pack` or `--household`; checking a file outside the data folder needs a change to the operation (a contract change, R22).

Checking a figures file outside the data folder awaits a contract-change issue (opened by the Orchestrator). Until then `figures check` reads only the figures files in the data folder.
