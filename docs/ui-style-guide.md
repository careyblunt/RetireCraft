# RetireCraft UI style guide

How RetireCraft screens are laid out, so each screen follows the same pattern. [docs/07](07-retirecraft-design-spec.md) §11 is the source of truth for what each screen holds; this guide says how a screen holds it. §11.9 of docs/07 cites it, and a screen brief cites it (docs/07 §11.7 C12).

The rules apply to every screen as it is redesigned. Income is the first (#453). A screen not yet redesigned keeps its present layout until its own issue.

A change to a rule here is made in a pull request that says why, and that updates every screen already following the rule, or opens an issue for each.

Sizes, gaps and padding come from craft-theme tokens and the app's shared helpers (docs/07 §11.7 C7). This guide never gives a number. For the scale itself, read storytold/craft-anything `docs/design-system.md` as guidance; RetireCraft doesn't use its crates.

## 1. Words

Every screen, heading, tile and task uses the same names for the same things.

| Word | Means | Not |
|---|---|---|
| **household** | The people, their accounts, income, spending and events, saved as one file. | "file", "case" |
| **person** | One of the household's one or two adults. | "member", "client" |
| **plan** | One set of choices about the household's future: retirement dates, assumptions, income and spending decisions. The code and ops call it a scenario. A household has one or more. | "scenario" (in the window), "projection" |
| **first plan** | The plan Create makes with the household (§11.8). | |
| **what-if** | A change tried on a plan without saving it (the What-if switch), or a further plan made to compare. | "sandbox", "simulation" |
| **stage** | One step of the planning cycle: set up, your details, check, your plan, try what-ifs, review each year (#460). | "phase", "level" |
| **hub** | A screen made of its output and the task tiles under it (§2). | "dashboard" |
| **task** | One operation the user does, such as adding or changing an income, on its own task screen (§4). | "wizard", "dialog" |

The menu's group names ("Your details", "Check", "Your plan") are the names of stages 2, 3 and 4.

## 2. The hub

A hub screen is, from top to bottom:

1. **The stage strip slot.** One line saying which stage the user is at and what's next (#460, M5). Until #460 fills it, the slot draws nothing and takes no space.
2. **Notices.** The screen's reading notices and warnings, as today.
3. **The output.** What the screen exists to show, such as Income's timeline. It comes first, so the result of a task is seen as soon as the task closes. Its notes and warnings go in a fold under it, "About this chart", closed at first, with one line outside it counting the warnings and the items with no date within the plan ("1 warning and 1 item with no date within the plan: see About this chart."), so nothing that pays nothing is hidden (rule 15, §5). The fold opens on its own when what that line counts changes. The output's keyboard and screen-reader ways in, such as "Show as table" and the item slider, stay outside the fold. This keeps the tiles in view without scrolling at the reference window size, 1920×1080.
4. **The tile grid.** One tile per task the screen offers (§3).
5. **The Next pointer,** optional. One line at the foot naming the next stage's screen, as a link (#460 fills it). It's drawn the same on every hub.

Nothing else goes on a hub:
- no inline add forms;
- no lists of items to pick before acting. The output shows the items, and each tile's status counts them;
- no inline details of an item, and nothing chosen on the hub: an item is chosen in its task's first question (§4), so the screen keeps no selection of its own;
- no section of another screen's things. A thing edited elsewhere is edited only there, as a person is on Households and Plans (#457);
- no explanations longer than a line. Those go in field help, or in a fold (§5).

## 3. Task tiles

A tile is a small panel for one task. It holds:

- **An icon** on the accent tile: `Panel::icon`, from the project's icon set.
- **A title** that says the task, verb first: "Add or change an income", "Add or change an annuity purchase".
- **One sentence** saying what the task does, through `Panel::description`.
- **A status line** in one of three states, and a fourth for a task that can't be done yet:
  - "Nothing yet": the collection is empty;
  - "N items", in the collection's own word: "3 incomes", "1 annuity purchase";
  - "Needs attention: …" with the reason in a few words, when something the task covers stops a run or raises a warning. It never relies on colour alone: the words say it.
  - "Needs … first", such as "Needs a pension pot first", when the task can't be done until something is added elsewhere; its task says where (#466 review).
- **One button** that opens the task, named as the title is. It's the tile's only control.

The planning journey (#460) reads its stage status from these same states, so "done" has one definition.

**The grid:**
- Tiles sit in a row, wrapping to the window's width. Every tile in a row is as high as the tallest: measure with `Panel::show_measured`, then set `Panel::least_height`, as Start does (#424). That stays until craft-libs gives a grid with equal heights (CL-29).
- Tiles in the grid are in reading order, and Tab follows it.
- A screen offers a tile only when its task can be done. When a task can't be done at all, such as a pack with no kinds of a thing, the tile is left out, and the screen says why only if the user would otherwise look for it.

## 4. Task screens

A tile's button opens its task screen, which takes the place of the hub inside the same menu entry. The menu keeps the hub's entry selected; a task screen is never a menu entry of its own.

A task screen is, from top to bottom:

1. **The heading,** naming the hub and the task: "Income: add or change an income".
2. **"Back to <hub>".** It does what Cancel does.
3. **For an "add or change" task, the first question is which item.** Each existing item by its name, then "A new one". Choosing an existing item fills the fields with its values. Remove, for an existing item, is here too, with the shared removal question.
4. **The fields.** Every choice the task needs is a field here, including whose it is (the owner) and which plan it's in. The hub never asks for a choice up front.
5. **The confirm button,** named for what it does: "Add the income", "Save the changes". Then **Cancel**.

**Confirming:**
- Confirming runs the same registered command the CLI and MCP use (AGENTS.md rule 14). The task screen changes nothing before that.
- On success the task closes, the hub shows the result in its output, and the live region says what changed: "Added the income Salary." The focus goes back to the button that opened the task.
- On a refusal the task stays open, with each problem beside its field, in words, and nothing typed is lost (docs/07 §11.7 C5).

**The plan and household it belongs to:**
- A task belongs to the plan and the household it was opened in, and records both as it opens.
- If either changes while it is open, the task closes. The live region says "The plan changed, so the task was closed." (or "The household changed, …"), adding ", and what was typed was not saved." when something was typed. The focus goes to the tile.
- It records the what-if mode as well, on or off. If the What-if switch is turned while it is open, the task closes, as for a plan change: an edit would otherwise land on the what-if copy, or on the plan, when the user typed with the other in mind. The live region says "What-if was switched on, so the task was closed." (or "switched off"), with the same addition when something was typed (#468).
- Confirming checks the plan, the household and the what-if mode again and refuses if any changed, as a second guard, saying which changed.

**Choosing another item:**
- With something typed for the item chosen, choosing another in the first question asks the shared discard question first. Discard moves to the item chosen. Keep editing puts the choice back, with the focus on it.

**Opening it again:**
- A link from another screen to an open task with something typed keeps that task, what was typed with it, and puts the focus on its heading. With nothing typed, the task opens afresh.

**Leaving without confirming:**
- Cancel, Back and Escape discard the draft. Escape counts wherever the focus was in the task as the last pass ended, a text field included. An open list takes its Escape first, to close.
- They ask first only if something was typed, using the shared question. With nothing typed, they close at once.
- The focus goes back to the tile's button.

**Focus:**
- Opening a task puts the focus on its heading and says it, as Create's steps do (CL-27). Tab then goes to the first question.
- There is no keyboard trap. Tab order follows the page.

## 5. How much text

The lead's rule (#428, #451): a screen says only what the user needs to answer it.

- **Field help** is one short line under its field.
- **Explanations** go in a fold: where a default comes from, how a figure was worked out, what a technical choice means.
- **Advanced questions** go in an "Advanced: …" fold. It's closed by default, and opens itself when it holds a value other than where a new item starts, or a problem (docs/07 §11.3).
- **A fold that holds explanations** as well as questions takes a plain title, such as Create's "Assumptions" (§11.8).
- **Never hide a blocker** (AGENTS.md rule 15). When something in a closed fold stops a run, one short line outside the fold says so and points into it.

## 6. Every screen

- **Keyboard and screen reader** (AGENTS.md rule 21, docs/07 §11.5):
  - every control is reached by Tab;
  - each control and drawn surface has a role and a translated name that starts with its visible label;
  - a change away from the focus is said in the live region.
- **Colour** is never the only signal.
- **The CLI and MCP don't change** when a screen is redesigned. A layout is UI only; every task runs a command that already exists. A task that needs a new command is a contract change (R22) and gets its own issue.
- **Screenshot mode** (docs/07 §11.6) can open each task screen, as `RETIRECRAFT_FORM` opens a form, so each task has a picture.

## 7. Redesigning a screen

A brief for a screen's redesign cites this guide, and its done-means include:

- the hub layout (§2): the output, then the tiles, and nothing else;
- one tile per task (§3), each with its three-state status line;
- tests that the hub holds only its output and its tiles, that each tile opens its own task, and that Tab runs through the output and then the tiles in reading order;
- each task on its own task screen (§4), with confirm, refusal, Cancel, Back, Escape and focus covered by tests that each fail under a mutation;
- no test weakened (AGENTS.md rule 31): a test of an inline form moves to its task screen, and isn't deleted;
- light and dark screenshots of the hub and of each task, read with the accessibility tree.

## 8. Decisions

| Date | Decision | By |
|---|---|---|
| 2026-12-15 | Screens become a hub of task tiles, each opening a task screen; choices made up front move into the task (#453). | Lead |
| 2026-12-15 | Income has two tiles, incomes and annuity purchases. A person's own details move to Households, and their plan dates to Plans (#457). Entitlements move to Assets and debts (#458, then #461). | Lead |
| 2026-12-15 | The words of §1, the stage strip slot, the three tile states and the Next pointer, for the planning journey (#460). | Lead |
| 2026-12-15 | The hub lists no items; a task screen is not a menu entry. | Orchestrator, accepted by the lead |
| 2026-12-15 | The shared pieces are in `crates/ui-egui/src/screens/task.rs`. A hub draws its tiles with `tile_grid`, each a `TaskTile` (icon, title, one sentence, `TileStatus`: `Nothing`, `Count` or `Attention`, and `Needs` since #466), and gets back which tile was pressed and each tile's button, for the focus to go back to. A task screen draws inside `TaskFrame::show` (heading, "Back to <hub>", the body, the confirm button, Cancel, and the discard question while it is asked); the screen then calls `TaskFrame::escape` and `TaskFrame::settle`, which says `Confirm` or `Leave`, or, after `TaskFrame::ask_switch` for another item, `Switch` (discarded) or `Stay` (kept). The screen holds the draft and runs the command; the frame changes no data. Its focusable heading is `outline::focus_heading`, which the Create form's steps also use (CL-27) (#455). | Implementer |
| 2026-12-15 | The first question of an "add or change" task is a radio group, one Tab stop whose arrows move between the items: each item by its name, with a short detail (an income's yearly amount), then "A new one". The task opens on "A new one", so a tile pressed by mistake asks nothing on Cancel. A link that opens a form from another screen ("Add income" on a results screen) opens the task on a new one (#455). | Implementer |
| 2026-12-15 | The shared question before a discard is titled "Discard the changes": "Discard what was typed? Nothing has been changed yet.", with Discard and Keep editing; Enter and Escape keep. Keep editing gives the focus back to the control that asked (Back or Cancel), or to the heading after Escape. "Something typed" means the draft differs from the item chosen, or from where a new one starts, so choosing an item is not typing. Leaving with nothing changed says "Nothing was changed." in the live region; so does confirming an existing item with nothing changed, which closes the task (#455). | Implementer |
| 2026-12-15 | The plan a task changes is the plan chosen in the top bar, named in the first question ("Which income in <plan>"), not a field of its own: the items offered, and the timeline the result shows on, are that plan's. §4 item 4 asks for a field. Accepted, given that a task belongs to the plan it was opened in (§4) (#455, #465 review). | Orchestrator, with the plan-bound task rule |
| 2026-12-15 | Remove, from a task, closes the task once the item is removed, and the focus goes back to the tile. Keeping the item at the removal question leaves the task open with the focus back on Remove (#459). A refusal of the name or amount is said beside that field; a refusal of the command, or of the task as a whole, in a notice at the top of the task (#455). | Implementer |
| 2026-12-15 | Escape is the window's unused Cancel (`with_window_intents`). The heading is no framework stop, so an Escape pressed while the heading had the focus as the last pass ended is read from the pass's keys. Escape is left to a question open over the task and to the warnings panel while it is open (#455). Superseded by the row on where the focus was, below. | Implementer |
| 2026-12-15 | A hub's output keeps its notes and warnings in a fold under it, with a one-line count of its warnings and undated items outside (#465 re-review), so the tiles are seen without scrolling at 1920×1080 (§2). On Income the timeline's picture is also only as high as its rows need, up to the 4:1 it had (#455). The fold is craft-ui's `Section`, whose heading is outline level 4 wherever it is drawn, so under the panel's level-2 title the outline skips level 3 until craft-ui lets a section's level be set (#356). The warnings' own line inside it is plain text. | Lead |
| 2026-12-15 | Where the focus was as a task's last pass ended is kept by `TaskFrame::settle`, every real pass: on the heading, or on another control inside the task, or with a list or menu open. Escape is read whichever control took it (`escape_mods`), across the passes of its frame, so a text field's Escape is Cancel and a list's stays the list's (#465 review). | Implementer |
| 2026-12-15 | The annuity purchase task asks whose pot it is ("Belongs to", each person) and then the pot ("Bought from", that person's pensions): choosing another owner chooses their first pension, moves a purchase bought at the old owner's retirement to the new owner's, and drops a survivor who is now the owner. A purchase has no id, so the task knows it by its place in the plan's list. Once that place holds another purchase, or none, the task closes and says "This annuity purchase was changed elsewhere, so its task was closed." Confirm and Remove also refuse in that case, as a backstop (#466 review). Each purchase is named by the pot it is bought from and when ("Annuity from Ellis workplace pension, bought at Ellis's retirement"), with "(2)" and so on added when two share that name. Its detail line is what it uses. The removal question and the timeline use the same name. "Something typed" is what would be saved, so a survivor's share typed and then dropped is no change. "Uses" switched back on a purchase brings back its value. The tile needs attention when the projection makes no purchase (#456). | Implementer |
| 2026-12-15 | The annuity tile is always offered. With no pension and no purchase its status is "Needs a pension pot first" (`TileStatus::Needs`, a fourth state that shows its line as given). Its task then says the household has no pension pot to buy from, links to Assets and debts with a new account's form, and its confirm refuses rather than seeming to save (rule 15) (#466 review). | Orchestrator |
| 2026-12-15 | Income's final layout (#459): the timeline, then the two tiles, and nothing else. The view model keeps no selection: what a task removes is named for the removal question only (`Item`). A model test that used a removed inline path, such as committing a whole income from its details, now goes through the task (choose it, type, confirm), and keeps its assertions. A hub's layout test reads the screen's parts from the accessibility tree's parentage, not from what is in view: after its heading and notices, only the output's panel and the tiles, in that order, so a section added under the tiles fails it even when it is scrolled out of sight or has no name. `save_in_task` also checks that the task closed, that nothing was said against the income, and that what was stored is what was asked for. | Implementer |
| 2026-12-15 | One home in `task.rs` for what every task shares (#473). `TaskPlace` is a task's binding: `TaskPlace::of(shell)` records the household, the plan and the what-if mode, and `closes(&now, typed)` gives the line to say when the task must close, the household before the plan and the plan before the what-if mode, and `refuses(&now)` the confirm guard's refusal, naming the same change; Income's two tasks and Households' use it, and the what-if mode is part of it (#468). `which_item(ui, label, items, new_one, chosen, focus)` is the first question: each `WhichItem` (key, name, detail), then "A new one" when `new_one` is set, the chosen radio taking the focus when asked; it returns the choice when it changed. Incomes, annuity purchases and Households' person choice use it. `series_chart_with` takes `ChartNotes`, as `timeline_chart` does, so a series chart can fold its line on reading it and its screen's notes into "About this chart"; the fold's count line now says "1 warning: see About this chart.", worded for any chart, and a timeline's lines in the fold still say what they are about. | Implementer |
| 2026-12-15 | The Accounts hub's first task, "Add or change an account" (#474), drawn under the chart and in front of the inline list, form and details, which stay until #480. Its first question's items and its kind choice come from `AccountsModel::task_items` and `task_kinds`, keyed by `Holding` and `HoldingKind`, each with one variant, `Account`, so #461 adds pension incomes as a second variant of each without rework (#471, decision 2). Two accounts of one name are told apart by "(2)" and so on, so no two choices share a name. With two people the owner starts unchosen ("No one chosen") and the confirm refuses until one is chosen: none is made up. An existing account's draft holds no balance and no decisions: those are recorded and changed in their own tasks (#475, #476). The fee stays in the "Advanced" fold, where #429 row 45 put it. The tile needs attention while an account has no balance recorded, naming it, or counting them when more than one. The kind is asked first, ahead of the other fields, so a kind can bring fields of its own. Once the account chosen is changed or removed elsewhere, the task closes and says "This account was changed elsewhere, so its task was closed.", as for annuity purchases (#466); confirm also refuses in that case, as a backstop. A fixed rate chosen in the task is held with no rate, and confirm refuses beside the rate until one is typed. The "(2)" name is used in the removal question, the announcement and the tile too (#487 review). | Implementer, rulings by the Orchestrator |
| 2026-12-15 | The Home and debts hub's first task, "Add or change a property" (#477), drawn under net worth and in front of the inline lists, forms and details, which stay until #481. Its model and view are in `home_debts_tasks.rs` and `home_debts_tasks_view.rs`, where #478 and #479 add theirs. A new property starts owned by every person in equal shares, as the inline form's does. The owners are checked on confirm, as people of the household whose shares add up to 100%, and a refusal is said beside "Owners"; a share typed outside 0–100% is refused by its field. A property chosen holds no opening value: its later values are recorded in "Record a value or balance" (#479). Its recorded values chart is drawn under the fields, in the task, its title at the level of the fields' group, under the task's heading (`series_chart_at`). A switch of the growth to a fixed rate, held until the rate is typed, counts as typed, and the confirm refuses beside "Yearly growth" while it is held. The task keeps the property as it was when chosen; once the household holds its settings otherwise (name, use, owners, growth, cost basis or the pack's facts: a value recorded elsewhere is not one of them), changed or removed elsewhere (by Undo, the CLI or another screen), the task closes and says "This property was changed elsewhere, so its task was closed" (adding that what was typed was not saved), and the confirm refuses in that case as a backstop, so it never undoes that change. The "(2)" name is used wherever the task names a property: its first question, the removal question, and the "Added" and "Changed" lines. The tile counts the properties ("1 property") or says "Nothing yet"; it has no attention state, since nothing about a property stops a run. | Implementer |
| 2026-12-15 | The Accounts hub's "Record a balance" task (#475), its own tile beside "Add or change an account" (#471, decision 4). Its first question uses `which_item` with no "A new one": each account by its "(2)" name, with its latest balance as the detail. A household of one account starts on it; with more, none is chosen, and the confirm refuses until one is, as the account task leaves a couple's owner unchosen; the refusal is the question's status, through `which_item`'s `alert` (#491 review). The month and the balance start empty and are required, each refusal said beside its field; the cost basis of a taxable account is in "Advanced: cost basis". The chosen account's recorded balances are a table above the fields. One confirm records one balance through `record_balance` (decision 5). A month that has a balance is replaced, as the command does, and the task says so under the month before the confirm, naming its cost basis too when it holds one; no cost basis is filled in. A cost basis typed for an account that no longer takes one is left out, and the announcement says so. One task is open at a time: a link to "Add or change an account" from another screen keeps "Record a balance" when something is typed in it, with the focus on its heading, and says why in the live region and in a notice at the top of the task ("Record a balance is still open with what was typed: record the balance or cancel it, then add the account."); otherwise it closes it. The task belongs to its account only while the account exists: removed elsewhere, the task closes and says "This account was removed elsewhere, so its task was closed."; a rename or another balance leaves it open. With no account the tile says "Needs an account first", and the task says so and links to "Add or change an account", whose task takes its place, while the pack offers a kind of account; with none, the task and its refusal say so, and never ask for an account that can't be added. | Implementer |
| 2026-12-15 | The Accounts hub's "Add or change contributions" task (#476). Its first question is which account in the plan, with no "A new one", since contributions belong to an account that exists; it opens on the household's first account, so the fields show something to change and Cancel asks nothing. The plan's whole policy for the account is one draft: items are added and removed in it, and only the confirm runs a command, one `set_policy`. Each field is named by its item's kind and place ("Contribution 2: name", "Matching tier 1: …"), so no two controls share a name; removing an item from the draft asks nothing, since nothing is removed until the confirm. A new item starts with no name, amount or rate, and a one-time contribution with its date waiting for a month ("A month" chosen, nothing typed); a date switched to a kind that needs a value is held empty in the draft. The confirm refuses beside every field still empty at once, and announces the first. An item added takes the focus on its first field; one removed gives it to its kind's add button. The task closes, and its confirm refuses as a backstop, when the account is removed or what the task edits changes elsewhere: the plan's recurring and one-time contributions and the employer's for the account (#492 review). The plan's decisions for the account are not the task's: one changed elsewhere, by an undo or the automation interface, leaves the task open and is kept, since the confirm takes them from the policy as it is then. A balance recorded or a rename leaves it open too. A link to add an account while it holds something typed keeps it, puts the focus on its heading and says why, at its top and in the live region, as "Record a balance" does; with nothing typed it gives way to the account task. The tile counts the plan's contributions, the employer's as one; with no account it says "Needs an account first", and its task says so, links to the account task and its confirm refuses (rule 15). | Implementer |
| 2026-12-16 | Pension incomes (the household's entitlements) are added, changed and removed in "Add or change an account" (#461, #471 decision 2), as `Holding::PensionIncome` and `HoldingKind::PensionIncome`. The first question, "Which account or pension income", lists the accounts and then the pension incomes, each pension income with its kind and who it is paid to as the detail; "(2)" and so on tell apart any two items of one name, account or pension income. The kind choice lists the pack's account kinds, then its pension-income kinds; choosing one of the latter makes the draft a pension income's, which asks its name, "Paid to" (shown as text once added, as its kind is), its facts with the advanced ones in "Advanced: new pension income" or "Advanced: about this pension income", and its decisions: "Decisions in every plan" for a new one, "Decisions in <plan>" for one chosen. A new one's decisions start unmade and, in a couple, it is paid to no one until chosen. Saving a changed one runs `update_entitlement` for its name and facts and then `set_policy` for its decisions, so it can be two steps to undo. The task closes when its pension income's name, facts or the plan's decisions about it change elsewhere, and its confirm refuses then, reading the household fresh. A link that finds a task with something typed keeps it and says so in the live region. The Entitlements section keeps only its heading, "Pension incomes", and a line pointing to the task until #480. | Implementer, rulings by the lead (#471) |
| 2026-12-16 | The Home and debts hub's "Record a value or balance" task (#479), its own tile beside "Add or change a property", always offered. Its model and view are in `value_task.rs` and `value_task_view.rs`, as "Record a balance" on Accounts is (#475), whose design it follows. Its first question uses `which_item` with no "A new one": each property, then each debt, by its "(2)" name, with its kind and latest amount as the detail; a property and a debt that still share a name get their kind after it ("Cottage, property"), so no two choices share one. A household with one property and no debt, or one debt and no property, starts on it; with more, none is chosen, and the confirm refuses beside the question. The month and the amount start empty and are required, each refusal said beside its field. The item chosen shows its recorded values or balances in a table above the fields. One confirm records one amount through `record_property_value` or `record_debt_balance`; the confirm is named for it ("Record the value", "Record the balance"). A month that has an amount is replaced, as the commands do, and the task says so under the month before the confirm. The task closes only when the plan, household or what-if mode changes, or when its own item is removed elsewhere ("This debt was removed elsewhere, so its task was closed."); a rename, another amount or another item's removal leaves it open with what was typed. A link to "Add or change a property" while something is typed keeps it, puts the focus on its heading and says why at its top and in the live region; otherwise it gives way. That is groundwork: no link reaches it yet, since no screen links into Home and debts and its own links show only with nothing to type. With no property and no debt the tile says "Needs a property or debt first", and the task says so and links to "Add or change a property" and to the hub's "Add a debt" form, until #478 gives debts their task. The inline record forms stay until #481. | Implementer |
| 2026-12-16 | Accounts' final layout (#480): the recorded balances' chart, then its three tiles, and nothing else. A way of viewing an output, such as "Group balances", and the output's headline figure, such as the total of the latest balances, are drawn in the output's panel over the picture, outside "About this chart" (`series_chart_headed`); the chart's notes, its line on reading it and each account left off it for having no balance recorded, go in the fold. Each test of a removed inline form moved to the task that does its job, keeping its assertions; a change a test needs made "elsewhere" runs the command through the shell's command path (`commit`), as the automation interface would. The two explanations the inline contributions gave, the rules' yearly limits and how a contribution's yearly rise is kept, are in the contributions task's "About contributions" fold, closed at first, after the task's sections so its heading nests under them, with a line at the task's top when a contribution of the account chosen rises in a way the task does not show (rule 15). A focus asked for after a task closes waits for a pass egui keeps: a pass the tile grid discards for new row heights draws its buttons at other ids (`pass::take`). | Implementer, rulings by the Orchestrator |
