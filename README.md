# simaster

Unofficial terminal-first CLI for SIMASTER UGM: scriptable, JSON-first,
agent-friendly. Built for students who prefer the shell, scripts, and AI agents
over a web UI.

**Status: pre-alpha.** There is no released binary yet. Offline diagnostics,
shell completions, web sign-in, identity/profile (`whoami`, `profile show`), and
read-only academic data commands (`schedule`, `grades`, `attendance`,
`transcript`, `exams`) are available. The KKN logbook and check-in commands
(`kkn`) are new: reading works with live SIMASTER, and commands that change data
are not yet tested there. Filling in lecturer evaluations (`edom`) is also new and
not yet tested with live SIMASTER.

[![CI](https://github.com/pendopo-dev/simaster/actions/workflows/ci.yml/badge.svg)](https://github.com/pendopo-dev/simaster/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.92-blue.svg)](crates/cli/Cargo.toml)

## Why

- **Terminal-first.** Read your profile, schedule, grades, attendance,
  transcript, and exams without leaving the shell.
- **Scriptable.** Human-readable output on a TTY, stable JSON when you ask for
  it, and documented exit codes.
- **Agent-friendly.** A predictable command grammar, a versioned JSON envelope,
  and no interactive prompts when JSON output is requested.
- **Small surface.** Read-only by default. Only `edom` and `kkn` can change data,
  and only with `--allow-write` and a confirmation.

## Install

There is no prebuilt binary yet. Build from source with Rust 1.92 or later:

```bash
cargo install --git https://github.com/pendopo-dev/simaster
```

## Quickstart

```bash
# Inspect the local environment without network access.
simaster doctor
simaster doctor --json | jq .

# Generate completions from the live command tree.
simaster completions bash > ~/.simaster.bash

simaster --help
simaster --version
```

`doctor` runs offline. Sign in with `simaster auth login`, then try
`simaster schedule today`.

For KKN, check in your whole group and record attendance for today's activities:

```bash
simaster kkn check-in --all --allow-write
simaster kkn attend --today --allow-write
```

Set it up with the [KKN guide](https://pendopo-dev.github.io/simaster/docs/kkn).

## Documentation

Read the docs at <https://pendopo-dev.github.io/simaster/docs>. They cover
sign-in, every command, JSON output, and exit codes. The same site hosts the
[SIMASTER API reference](https://pendopo-dev.github.io/simaster/openapi/).

Run the site locally with [Bun](https://bun.sh):

```bash
bun install
just docs-dev
```

The SIMASTER web API spec lives in `openapi/`. Lint it with `just api-lint`.
Format non-Rust files with `bun fmt`; `just site` also runs `bun lint` and
`bun check` on the docs site.

## Contributing

Contributions are welcome. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) first.
Small documentation fixes can go straight to a pull request; behavior changes
need an issue and a test. Authentication, endpoint, and security changes need a
second reviewer.

## Security

Do not open a public issue for a vulnerability. Use GitHub Security Advisories
as described in [`SECURITY.md`](SECURITY.md). Never include credentials,
cookies, tokens, authorization codes, or real student data in an issue, pull
request, fixture, or log.

## License

Licensed under either of:

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT License ([`LICENSE-MIT`](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in this project is dual-licensed under
the same terms, without additional conditions.

## Disclaimer

`simaster` is an unofficial project. It is **not affiliated with, endorsed by,
or supported by Universitas Gadjah Mada (UGM)**. Use it only with your own
account—or for KKN groupmates who have given you explicit consent for
checkpoint check-in—in compliance with UGM policies and applicable law. The
project does not provide credentials, does not bypass authentication or
authorization, and comes with no warranty. You are responsible for the requests
you make and for protecting your own data.

## Acknowledgements

Community KKN automation work informed the web-session and CAS sign-in design.
Endpoint claims are `unverified` unless UGM documents them. The mobile app's
client ID, embedded secret, tokens, cookies, and custom-scheme redirect are not
included.
