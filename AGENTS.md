## Constraints

- Official UGM ID OAuth 2.0/OIDC documentation is the primary auth evidence. Prior-art mobile-app analysis is secondary evidence for the vNext data adapter.
- Read-only by default. Writes require a separate milestone and an RFC.
- No embedded mobile client secret and no multi-user token reuse.
- No live authenticated SIMASTER calls in PR CI. A public `/health` check and mocked discovery/token/user endpoints are the test boundary.
- Every endpoint claim is marked `documented by UGM` or `unverified`, and `live-tested: no` unless an authorized live test is recorded.
- A command is not "done" until its help, JSON contract, exit codes, tests, and docs agree.

## Non-goals

- A web UI, mobile app, or browser extension.
- A general SIMASTER administration tool for staff.
- Credential sharing, token pooling, or proxy accounts.
- The mobile app's embedded client secret or custom-scheme redirect as a usable credential.
- A password grant, a standalone CAPTCHA-solving service, MFA bypass, rate-limit evasion, or WAF evasion. Local offline classification of image challenges for the user's own login is in scope (see the auth feature).
- Scraping other people's data, enumerating accounts, or using `/user/username/{username}`.
- Write operations before M5, or any write that is not explicitly opt-in.
- A backend-for-frontend in v0. Revisit only through an RFC if DTI requires a confidential client and no user-supplied client is workable.
- A claim of UGM affiliation or endorsement.
- A guaranteed upstream compatibility promise for an undocumented API.

## Code structure

- Keep the single-crate layout (`docs/adr/0001-single-crate.md`) and name files strictly by architectural role (e.g. `auth/web.rs`, `api/web.rs`, `cli/academic.rs`) rather than splitting into ad-hoc subfeature files to chase an arbitrary line limit.
- Strict layer boundary: `src/main.rs` (`cli/`, `error.rs`, `output.rs`) is the CLI adapter only; `src/lib.rs` (`auth/`, `api/`, `profile/`) is the reusable `simaster` core library. Dependency direction is strictly one-way (`cli -> core`).
- Core library modules must never depend on `clap`, terminal prompts/I/O, stdout/stderr formatting, exit codes, or CLI command strings in error messages; canonical error codes live on `simaster::Error::code()`, and CLI hints/formatting live in `src/error.rs`.
- Keep transport/storage seams injectable (`Web::with_cookie`, CAPTCHA callbacks, single `simaster::config_dir()`) so future MCP servers, SDKs, or HTTP APIs can reuse the core library without touching disk or terminal I/O.
- No re-exports.
- No `#[path = "..."]`.
- No `include!`.

## Documentation

- Repository docs describe current state only. No plans, milestones, or delivery history.
- Task state lives in GitHub Issues/milestones; scratchpads live in gitignored `docs/plans/`.
- Human docs are indexed from `README.md`; agent instructions are `AGENTS.md` and `docs/agents/`.

## Agent skills

### Issue tracker

Issues live in the repo's GitHub Issues, driven with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Five canonical triage roles map 1:1 to label strings (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` at the repo root, ADRs in `docs/adr/`. See `docs/agents/domain.md`.
