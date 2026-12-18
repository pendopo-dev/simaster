# Architecture

SIMASTER uses one Cargo package with a CLI binary and Rust library. The binary
parses arguments and maps errors to process exit codes. The library contains reusable feature modules. The binary owns the CLI adapter.

```text
src/
├── main.rs      Process entry and exit codes
├── lib.rs       Feature modules, the library `Error`, and HTTP status mapping
├── output.rs    `schema_version: 1` JSON envelope and timestamps
├── auth/
│   ├── mod.rs   Pending login, callback validation, local session store
│   ├── oidc.rs  UGM ID discovery, code exchange, and ID-token verification
│   └── web.rs   Web and CAS login, challenge handling, cookie reuse, and session HTML fetch
├── profile/
│   └── mod.rs   UGM ID `/api/me` identity and `/user/me` profile queries
├── api/
│   ├── mod.rs   Adapter selection and domain models (`schedule`, `grades`, `attendance`, `transcript`, `exams`)
│   ├── web.rs   SIMASTER web HTML semester selection and table parsers (`unverified`, `live-tested: yes`, manual captures in #72 and #74)
│   └── vnext.rs SIMASTER vNext `schedule today` adapter (`experimental`, `unverified`, `live-tested: no`)
└── cli/         Argument parsing, browser and loopback, JSON and terminal output
```

The CLI calls `auth::begin_login`, opens the authorization URL, and supplies the
loopback request target to `PendingLogin::complete`. Auth validates the callback,
exchanges the code, and persists the session. Callers receive typed session
metadata and errors. The feature module has no dependency on clap, terminal
output, or a browser launcher. The web feature passes each challenge to a
caller callback and submits the answer — model-classified image challenges
first, human answers otherwise — in the same HTTP session.

Put each new reusable operation in its feature module and keep its command
mapping in `cli/`. A Rust SDK consumer can call the same feature operations
directly. An MCP entry point can map those operations to tool results and
report when interactive login is needed. See [ADR 0001](adr/0001-single-crate.md)
for package split criteria.

Semester selection reads the `#sesiId` option tokens from the `view` page it
just fetched and uses the matching token for one `content` request; tokens
are per-session and are never stored or logged.

## Verification

Browser login tests use local HTTP mock discovery, token, and JWKS endpoints.
The callback crosses a loopback listener and the test stores the session in
a temporary `0600` file. PR CI makes no authenticated SIMASTER or UGM ID calls.
See [Authentication](AUTH.md) for endpoint evidence and
[the CLI contract](CLI-CONTRACT.md) for help, output, and exit codes.
