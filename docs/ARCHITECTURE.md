# Architecture

SIMASTER uses one Cargo package with a CLI binary and Rust library. The binary
parses arguments and maps errors to process exit codes. The library contains reusable feature modules. The binary owns the CLI adapter.

```text
src/
├── main.rs      Process entry and exit codes
├── lib.rs       Feature modules, the library `Error`, and HTTP status mapping
├── output.rs    `schema_version: 1` JSON envelope and timestamps
├── auth/
│   ├── mod.rs   Local auth module root
│   ├── store.rs User-private `0600` local session file storage
│   └── web.rs   Web and CAS login, challenge handling, cookie reuse, and session HTML fetch
├── profile/
│   └── mod.rs   SIMASTER web `/akademik/data_mahasiswa/pddikti_biodata` identity and profile queries
├── api/
│   ├── mod.rs   Domain models and web read entry points (`schedule`, `grades`, `attendance`, `transcript`, `exams`)
│   └── web.rs   SIMASTER web HTML semester selection and table parsers (`unverified`, `live-tested: yes`, manual captures in #72 and #74)
└── cli/         Argument parsing, browser and loopback, JSON and terminal output
```

The CLI calls `auth::web::Web` to reuse or establish a local SIMASTER web
session, passing each CAPTCHA challenge to a caller callback and submitting
the answer in the same HTTP session. The feature module has no dependency on
clap, terminal output, or a browser launcher.

Put each new reusable operation in its feature module and keep its command
mapping in `cli/`. A Rust SDK consumer can call the same feature operations
directly. An MCP entry point can map those operations to tool results and
report when interactive login is needed. See [ADR 0001](adr/0001-single-crate.md)
for package split criteria.

Semester selection reads the `#sesiId` option tokens from the `view` page it
just fetched and uses the matching token for one `content` request; tokens
are per-session and are never stored or logged.

## Verification

Web login, profile, and academic read tests use local HTTP mock servers with
sanitized HTML fixtures and temporary `0600` session files. PR CI makes no
authenticated SIMASTER calls. See [Authentication](AUTH.md) for endpoint
evidence and [the CLI contract](CLI-CONTRACT.md) for help, output, and exit
codes.
