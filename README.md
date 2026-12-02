# RetireCraft

A desktop retirement planner that runs entirely on your own computer. It projects a household's
finances from today to the end of life, shows how uncertain that projection is, and lets you
compare your own decisions side by side: when to retire, when to take a state pension, how much
to spend, and which accounts to draw from first.

RetireCraft 1.0 will plan for households in the United States and the United Kingdom. It is a
Craft app, written in Rust with egui, and every feature can also be reached from a command line
and an MCP server.

**Status:** in early development. There is no release yet. The design is in
[docs/07-retirecraft-design-spec.md](docs/07-retirecraft-design-spec.md).

**Not advice.** RetireCraft projects the consequences of the assumptions and choices you enter.
It does not recommend products, providers or courses of action.

## Building

Install Rust with [rustup](https://rustup.rs); the compiler version is pinned in
`rust-toolchain.toml` and installed automatically. Then:

```sh
cargo install --locked cargo-deny
cargo xtask ci
```

Contributors and coding agents: read [AGENTS.md](AGENTS.md) first.

## Licence

MIT (see [LICENSE](LICENSE)). Third-party material is listed in [ATTRIBUTION.md](ATTRIBUTION.md).
