---
issue: 159
title: What the Income screen can't change yet
headless: yes. Every item below can be changed through ops from retirecraft-cli and over MCP: people with `add_person`, `update_person` and `remove_person`, and the rest by sending the whole stream to `update_stream` or the whole list to `set_annuity_purchases`. Only the screen lacks the controls.
---

- People are not added or removed on the Income screen. It says so under the list.
- An income stream's kind (an amount in plan-start money, or a defined-benefit pension's first payment) and the share that continues after a death are shown, not changed. A new stream is in plan-start money and nothing continues after a death.
- An annuity purchase's survivor and guaranteed period are shown, not changed. A new purchase has neither.
- A start or end date set as months before a death, a pack milestone, a debt cleared or an event is shown in words and can't be changed to another such date on the screen. The screen offers the plan's start and end, a month, and each person's retirement, age or death.
- The timeline stops what is paid to a person at their death. A survivor's pension or a stream's survivor share is not drawn.
- Months and dates of birth are shown as ISO dates, not in the locale's form.
- The new-item forms and the forms of an item shown keep a date, a rise or an annuity's amount switched to one that needs a value at its old value until the value is typed, and say so beside the field.
