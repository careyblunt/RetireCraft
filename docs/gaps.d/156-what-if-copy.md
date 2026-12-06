---
issue: 156
title: The screens' what-if copy is built in the UI, not by ops `what_if`
headless: no gap there. Over MCP and from retirecraft-cli, `what_if` applies the held edits to its own copy, with its own checks. The difference is only in what the desktop screens show.
---

- In the what-if mode the Accounts and Home and debts screens show the household with the held edits applied. They build that copy themselves (`crates/ui-egui/src/screens/common.rs`, `read_household`): `get_household`, held in `Session::without_store()`, with each held edit replayed through `retirecraft_ops::call`.
- Ops `what_if` builds its copy with `Session::scratch`, which keeps the session's data root and the figures it reads now, and checks each edit first (`checked`: the op is an edit, its `household` matches, a removal has `confirm: true`). The screens' copy has no data root and the built-in figures only, and skips `checked`.
- Since #157 the Cash flow screen and the Tax year inspector read the same copy in the what-if mode: ops `what_if` gives no `explain_year`, so they project that copy and explain its years. Explained years from `what_if` are part of #189.
- So an edit that needs the session's figures or data root, or that `checked` refuses, can read differently on these screens than in a `what_if` run. The screens also try a new edit on that copy before the shell holds it, so the same difference applies to which edits are held.
- An ops entry point that returns the `what_if` copy's household would remove the difference. That is a seam change (R22), so it is not made here.
- Since #189 ops gives explained years: `what_if` with `include: ["years"]` (and optional `tax_years`) returns the edited copy's `explain_year` bodies. The Cash flow screen and the Tax year inspector move to it in the #189 UI change, which removes the bullet about them.
