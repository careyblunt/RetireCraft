---
issue: 83
title: US pack state tax, part 2: what Pennsylvania, Illinois, Georgia, North Carolina, New Jersey and Virginia leave out
headless: yes. The CLI and MCP results carry the same state tax lines and warnings, and read the same person facts.
---

- Georgia carries 2026's rate and standard deduction into 2027 on, with `us.ga_2027_step_undetermined`, until the 1 December 2026 determination is read (us.md §9 Q44).
- North Carolina keeps 3.99% from 2027 on, with `us.nc_rate_after_2026_unsettled` (us.md §9 Q45). The State 401(k) and 457 Bailey route and uniformed services retired pay are not modelled (§9 Q46).
- North Carolina's Bailey fact is per person, like the government pension fact, so it covers all of a person's government pension (us.md §17.11 asks for an entitlement fact; defined benefit streams carry no pack facts).
- New Jersey basis is not tracked: withdrawals and conversions are taxed at the federal amounts (`us.nj_basis_not_tracked`, §9 Q50(b)). The other retirement income exclusion above $100,000 of total income follows Worksheet D, not the unread statute (`us.nj_exclusion_statute_unread`, §9 Q49). A conversion at 62 or over is excluded (`us.nj_conversion_excluded`, §9 Q50(a)).
- New Jersey takes traditional 401(k) deferrals off wages and keeps those to an account marked "This is a 403(b) plan" in; year-to-date deferrals are kept in whenever the person has such an account, since which plan they went to is not entered. The medical and other deductions and the dependant exemptions are left out (§9 Q59).
- Pennsylvania: periods are yearly, so the year a person retires counts as a year at work for employer-plan and annuity payments.
- Pennsylvania: the margin's next dollar is pension income PA leaves out, so it shows no PA tax on a withdrawal PA would tax (before separation, or penalised).
- Pennsylvania: an annuity's payments and year-to-date pensions are taxed while the person is still at work, and year-to-date pensions also before 59½; the early part of a Roth withdrawal is taxed; PA basis in a pension is not tracked. A loss in one class of income does not reduce another, and no loss is carried.
- Virginia measures each spouse's VAGI for the spouse tax adjustment as their own income in federal AGI, and the filing threshold before the age deduction, as the statute reads (§9 Q52).
- Georgia scales each person's gains by the federal $3,000 loss limit pro rata when the household's net loss exceeds it.
- North Carolina: a person with both a Bailey-vested and a non-vested government pension is treated as if all of it were vested (decided, Orchestrator, 2026-12-04, PR #154).
