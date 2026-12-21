---
issue: 601
title: The annuity task offers "Take any tax-free share first" to a household whose pack has no such rule
headless: yes. The automation interface takes `tax_free_first` as data and the US pack ignores it; only the window offers the choice.
---

- The annuity task shows "Advanced: tax-free share" for every pack, though only the UK pack has the rule. The pack gives no way to say whether it has one (`Rules::annuity_purchase` takes the flag; nothing lists the options a pack's annuity purchase has), so hiding it for the US needs a contract-change issue (R22). The same missing signal stops the pension task showing a person's full retirement age and earliest claim month beside the claim field: the pack's milestones carry them, but nothing says which milestones belong to which kind. The claim month itself shows as ISO until craft-libs CL-28 (#425).
