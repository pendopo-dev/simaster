# simaster

Unofficial terminal-first CLI for SIMASTER UGM: scriptable, JSON-first,
agent-friendly. Built for students who prefer the shell, scripts, and AI agents
over a web UI.

**Status: pre-alpha.** There is no released binary yet. Offline diagnostics,
shell completions, web login (default), browser authentication, identity/profile
(`whoami`, `profile show`), and read-only academic data commands (`schedule`,
`grades`, `attendance`, `transcript`, `exams`) are available.

[![CI](https://github.com/pendopo-dev/simaster/actions/workflows/ci.yml/badge.svg)](https://github.com/pendopo-dev/simaster/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.92-blue.svg)](Cargo.toml)

## Why

- **Terminal-first.** Read your profile, schedule, grades, attendance,
  transcript, and exams without leaving the shell.
- **Scriptable.** Human-readable output on a TTY, stable JSON when you ask for
  it, and documented exit codes.
- **Agent-friendly.** A predictable command grammar, a versioned JSON envelope,
  and no interactive prompts when JSON output is requested.
- **Small surface.** Read-only by default. Write operations are not available.

## Install

Prebuilt binaries for Linux, macOS, and Windows are attached to tagged
[GitHub Releases](https://github.com/pendopo-dev/simaster/releases) (with
`SHA256SUMS.txt` and `cargo-binstall` metadata):

```bash
cargo binstall --git https://github.com/pendopo-dev/simaster
```

Or build from source (requires Rust 1.92+, edition 2024):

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

`doctor` runs offline. Browser login requires a DTI-registered UGM ID public
client. See [Authentication](docs/AUTH.md) for setup.

## Commands

| Command | Status | Notes |
|---|---|---|
| `simaster doctor` | available | Offline environment and config checks. |
| `simaster doctor --json` | available | Stable envelope, `schema_version: 1`. |
| `simaster completions <shell>` | available | `bash`, `zsh`, `fish`, `powershell`, `elvish`. |
| `simaster auth login` | available | Web login (default) or browser PKCE (`--method browser`) with a registered UGM ID client. |
| `simaster auth status` | available | Local session metadata and expiry. |
| `simaster auth logout` | available | Remove the local session file. |
| `simaster profile show` | available | Student profile from SIMASTER web biodata. |
| `simaster whoami` | available | Basic identity (`username`, `name`, `email`) from SIMASTER web. |
| `simaster schedule today` | available | Today's class schedule (web adapter; experimental vNext fallback). |
| `simaster schedule week` | available | Weekly class schedule (web adapter; `NOT_IMPLEMENTED` on vNext). |
| `simaster grades list` | available | Recorded course grades (web adapter; `NOT_IMPLEMENTED` on vNext). |
| `simaster grades summary` | available | IPS and IPK (web adapter; `NOT_IMPLEMENTED` on vNext). |
| `simaster attendance summary` | available | Per-course attendance summary (web adapter; `NOT_IMPLEMENTED` on vNext). |
| `simaster attendance show <course-code>` | available | Per-meeting attendance for one course (web adapter; `NOT_IMPLEMENTED` on vNext). |
| `simaster transcript show` | available | Provisional transcript (web adapter; `NOT_IMPLEMENTED` on vNext). |
| `simaster exams list` | available | Midterm and final exam schedule (web adapter; `NOT_IMPLEMENTED` on vNext). |

`schedule week`, `grades`, `attendance`, and `exams list` read the current
semester by default; pass `--semester "Gasal 2024/2025"` for another one.

## Authentication

```bash
simaster auth login
simaster auth status --json
simaster auth logout
```

Web login reuses a valid local session or prompts for credentials (or reads
the password from stdin with `--username <user> --password-stdin`). If CAS
presents a CAPTCHA, it is saved to a temp file, opened in a local viewer, and
answered at the terminal prompt. Browser PKCE is available
with a registered UGM ID public client. See [Authentication](docs/AUTH.md)
for setup and verification status.

## Agentic usage

- Add `--json` to get machine-readable output. The envelope is versioned with
  `schema_version`; see [`docs/CLI-CONTRACT.md`](docs/CLI-CONTRACT.md).
- Diagnostics go to stderr; structured output goes to stdout.
- Login uses exit codes 3 for authentication, 4 for network or rate limit, and
  5 for unexpected upstream responses. See [the CLI contract](docs/CLI-CONTRACT.md).
- The CLI is read-only. Write commands and a read-only `api` escape hatch are
  tracked in [GitHub Issues](https://github.com/pendopo-dev/simaster/issues).
- Browser login is interactive; `--json` does not remove the browser step.
- Set `NO_COLOR=1` for stable terminal output. `RUST_LOG` controls stderr
  logging.

## Documentation

| Document | Purpose |
|---|---|
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Layers, module map, current command flow, error model, testing. |
| [`docs/AUTH.md`](docs/AUTH.md) | Authentication methods, flows, endpoints, storage, threat model. |
| [`docs/SIMASTER-VNEXT-API.md`](docs/SIMASTER-VNEXT-API.md) | OpenAPI reference for APK-derived vNext and related API routes. |
| [`docs/CLI-CONTRACT.md`](docs/CLI-CONTRACT.md) | Command grammar, flags, JSON envelope, exit codes, env vars. |
| [`docs/adr/0001-single-crate.md`](docs/adr/0001-single-crate.md) | Why the project uses one crate. |
| [`docs/adr/0002-auth-strategy.md`](docs/adr/0002-auth-strategy.md) | Why UGM ID PKCE is primary and web remains the fallback. |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Setup, tests, branches, commits, review, release. |
| [`GOVERNANCE.md`](GOVERNANCE.md) | Roles, consensus, RFCs, maintainer lifecycle. |
| [`SECURITY.md`](SECURITY.md) | Reporting, scope, credential rules, disclosure. |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Contributor Covenant 2.1. |

Task state lives in [GitHub Issues](https://github.com/pendopo-dev/simaster/issues).

### Browse and update the API docs

From the repository root, serve the documentation directory locally:

```bash
python3 -m http.server 8765 --directory docs
```

Open <http://localhost:8765/api/> for the interactive Scalar reference. The
viewer loads its UI from a CDN and reads the web and vNext OpenAPI files from
`docs/openapi/`.

Regenerate the vNext catalog from a Postman collection and check for drift with
the same collection:

```bash
bun scripts/sync-spec.ts path/to/SIMASTER.postman_collection.json
bun scripts/sync-spec.ts --check path/to/SIMASTER.postman_collection.json
bun test scripts/sync-spec.test.ts
just api-lint
```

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
account, in compliance with UGM policies and applicable law. The project does
not provide credentials, does not bypass authentication or authorization, and
comes with no warranty. You are responsible for the requests you make and for
protecting your own data.

## Acknowledgements

The official UGM ID OAuth 2.0/OIDC documentation is the primary source for the
authentication design:

- [UGM ID Swagger UI](https://oauth.simaster.ugm.ac.id/docs)
- [UGM ID OpenAPI 3.1 specification](https://oauth.simaster.ugm.ac.id/openapi.json)
- [UGM ID OIDC discovery](https://oauth.simaster.ugm.ac.id/.well-known/openid-configuration)
- [UGM ID public health check](https://oauth.simaster.ugm.ac.id/health)

Prior-art static analysis of the official mobile app, especially
[`gafnaa/vnext-reveng`](https://github.com/gafnaa/vnext-reveng), is secondary
evidence for the vNext **data adapter**, not for authentication. Community KKN
automation work informed the web-session and CAS fallback design. Official UGM
ID behavior is `documented by UGM` and `live-tested: no` except the public
health check; prior-art endpoint claims are `unverified`. Static analysis is
evidence of client code, not server behavior. The mobile app's client ID,
embedded secret, tokens, cookies, and custom-scheme redirect are not included.
