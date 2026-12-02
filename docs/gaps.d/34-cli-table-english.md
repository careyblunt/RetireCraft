---
issue: 34
title: The CLI's projection table is in English only
headless: yes. This gap is in the CLI itself; `--json` carries codes and numbers, not words.
---

`retirecraft-cli project` writes its table (headings, the method and amounts lines, the shortfall sentence, the figures and warnings lines) in English. The desktop app's words go through the catalogue in `retirecraft-ui`; the CLI has no catalogue yet. Amounts already follow the system's region. Until the CLI reads the catalogue, a user in another language reads the table in English.
