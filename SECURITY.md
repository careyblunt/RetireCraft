# Security

Please report a vulnerability privately through this repository's
**Security → Report a vulnerability** (GitHub private advisory), not in a public issue.

RetireCraft keeps your data in files on your own computer. Its only network request is the
optional update check, which you are asked about first. The MCP server (`retirecraft-cli mcp`)
only reads files inside `--automation-read-root` and only writes inside
`--automation-write-root`, and starts no other program. A way around either of those is a
security bug.

Releases are accepted by the updater only with a `SHA256SUMS.txt` signed by the project's
release key. If that key is lost or exposed, a release signed with the second, offline key
replaces it (docs/07 §13.5). This section will describe the rotation in full before the first
release.
