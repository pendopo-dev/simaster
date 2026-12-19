## Code structure

- Rust crates live in `crates/` (Cargo workspace); Bun apps live in `apps/` (Bun workspace); OpenAPI files live in `openapi/`.
- Keep `simaster` a single crate in `crates/cli`, naming files by architectural role (e.g. `auth/web.rs`, `api/web.rs`, `cli/academic.rs`) instead of splitting into ad-hoc subfeature files.
- One-way layer boundary (`cli -> core`): `crates/cli/src/main.rs` (`cli/`, `error.rs`, `output.rs`) is the CLI adapter; `crates/cli/src/lib.rs` (`auth/`, `api/`, `profile/`) is the reusable core library.
- Keep core library modules free of `clap`, terminal prompts/I/O, stdout/stderr formatting, exit codes, and CLI command strings in error messages. Put canonical error codes on `simaster::Error::code()` and CLI hints/formatting in `crates/cli/src/error.rs`.
- Keep transport and storage seams injectable (`Web::with_cookie`, CAPTCHA callbacks, `simaster::config_dir()`) so core logic stays usable without disk or terminal I/O.
- No re-exports, no `#[path = "..."]`, and no `include!`.

## Testing & checks

- Use sanitized fixtures and local mock servers in tests; do not make live authenticated SIMASTER calls.
- Run `just check` (fmt, clippy, tests, docs, site) to verify changes.

## Docs & agent pointers

- Human docs live in `README.md`, community files, and `apps/docs/content/docs/`; write docs site pages in plain language, short sentences, examples first.
- Issues and triage: `docs/agents/issue-tracker.md`, `docs/agents/triage-labels.md`.
- Domain glossary: `GLOSSARY.md` (`docs/agents/domain.md`).
- Scratchpads: gitignored `docs/plans/`.
