---
issue: 110
title: US warnings with no English text yet
headless: yes. ops gives each of these warnings the message "There is no description of the warning `<code>` in this version", with its code and data, so the CLI and MCP say the same as the window.
---

- The US pack raises warnings that have no text in `crates/juris-us/src/warning_texts.rs`, among them `us.ira_limit`, `us.ira_not_deductible`, `us.roth_ira_income_limit`, `us.deferral_limit`, `us.simple_deferral_limit`, `us.roth_catch_up_required`, `us.hsa_limit`, `us.sep_limit`, `us.sep_member_contribution_not_modelled`, `us.annual_additions_limit`, `us.compensation_limit`, `us.employer_to_pre_tax`, `us.employer_contribution_not_limited` and `us.match_follows_member`. Each is said to have no description, with its code and data in the details. Writing them, worded from `docs/rules/us.md`, is #334.
