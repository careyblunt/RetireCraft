---
issue: 32
title: Stream labels the core builds are not translated
headless: yes. The CLI and the MCP results show the same ids, so they need the same mapping.
---

The core builds some projection lines itself, and their `StreamInfo::name` is not text a user has entered:

- an annuity bought in the run is named by its language-free id, `annuity.<account>.<index>`, with `.guarantee` and `.survivor` suffixes;
- a survivor's continuation is named "<stream name> (survivor share)", ported from eelozano.

The core holds no translated text (R14). The display, in the UI, the CLI and MCP, must turn these ids and suffixes into translated labels through craft-i18n. Until it does, users see the raw id or the English suffix.
