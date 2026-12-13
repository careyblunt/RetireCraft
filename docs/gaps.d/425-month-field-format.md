---
issue: 425
title: Month fields show and take only ISO YYYY-MM, not the region's month form
headless: yes. The CLI and MCP take and give months as ISO `YYYY-MM` data by design; only the window's month fields are affected.
---

- A month field in the window (plan start, retirement month, balance and value months, event months, a loan's end) shows `2035-09` and accepts only `YYYY-MM` when typed, whatever the region. Date fields with a day already follow the region. It waits on craft-libs (CL-28 in docs/craft-libs-requests.md).
