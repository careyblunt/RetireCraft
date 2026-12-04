---
issue: 164
title: The tester build's window offers no US pack
headless: yes. The CLI and the MCP server offer every pack, the US pack included; only the window is limited. This is a recorded difference from AGENTS.md rule 14 for the tester build.
---

The first tester build is UK-only (decided by the lead, 2026-12-04). Without the `all-packs` build feature of `retirecraft` and `retirecraft-ui`, the window offers only the UK pack and the flat test pack: Start lists no sample of another pack, and a household file of another pack, such as a US one, is refused with an error toast that names the pack and says the command-line tool and the MCP server open it. A build with `all-packs` offers every pack. The gap closes when the release build turns `all-packs` on, or the limit is removed.
