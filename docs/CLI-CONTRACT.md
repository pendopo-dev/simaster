# CLI contract

The stable contract for the commands, flags, output, exit codes, configuration, and agent behavior that exist today. Contracts for work that is not implemented are tracked in [GitHub Issues](https://github.com/pendopo-dev/simaster/issues); a command is available only when it appears here as `available` and in tests.

## Command grammar

Commands are noun-verb; the noun names a resource or surface and the verb names an action. `doctor` and `completions` are intentional exceptions because they are tools, not resources.

| Command | Status | Surface | Notes |
|---|---|---|---|
| `simaster doctor` | available | local | Offline diagnostics. |
| `simaster doctor --json` | available | local | Stable envelope; `schema_version: 1`. |
| `simaster completions <shell>` | available | local | `bash`, `zsh`, `fish`, `powershell`, `elvish`. |
| `simaster auth login` | available | UGM ID | Web login or browser PKCE with a registered public client. |
| `simaster auth status` | available | local | Read local session metadata and report local expiry. |
| `simaster auth logout` | available | local | Delete the local session from keyring and fallback file. |
| `simaster profile show` | available | UGM ID | Full profile from `/user/me`. |
| `simaster whoami` | available | UGM ID | Basic identity from `/api/me`. |
| `simaster schedule today` | available | web / vnext-gateway | Today's class schedule (`vnext-gateway` is `experimental`). |
| `simaster schedule week` | available | web | Weekly class schedule (`NOT_IMPLEMENTED` without a web session). |
| `simaster grades list` | available | web | Course grades (`NOT_IMPLEMENTED` without a web session). |
| `simaster grades summary` | available | web | IPS and IPK (`NOT_IMPLEMENTED` without a web session). |
| `simaster attendance summary` | available | web | Per-course attendance summary (`NOT_IMPLEMENTED` without a web session). |
| `simaster attendance show <course-code>` | available | web | Per-meeting attendance for one course (`NOT_IMPLEMENTED` without a web session). |
| `simaster transcript show` | available | web | Provisional transcript (`NOT_IMPLEMENTED` without a web session). |
| `simaster exams list` | available | web | Midterm and final exam schedule (`NOT_IMPLEMENTED` without a web session). |

Login accepts `--method auto|web|browser`. Auto chooses browser when
`SIMASTER_CLIENT_ID` is set, and web otherwise. Web accepts an optional
`--username`, reuses a valid local session, prompts for credentials on a
terminal, and answers image CAPTCHAs with the ddddocr model first (downloaded
once into the cache directory), prompting
only for audio challenges, model misses, or retries after a rejection.
Browser requires a registered client ID and binds
`127.0.0.1:53682/callback` for up to five minutes. If web login requires
browser interaction, it can switch to PKCE with a configured client ID.

## Global flags

| Flag | Effect |
|---|---|
| `--json` | Emit machine-readable JSON on stdout. |
| `--verbose` | Set the stderr log filter to `debug` unless `RUST_LOG` overrides it. |
| `--help`, `-h` | Print help and exit 0. |
| `--version`, `-V` | Print `simaster <version>` and exit 0. |

A flag not in this table is not accepted. New flags update this table and the command help in the same change.

| Command flag | Commands | Effect |
|---|---|---|
| `--semester <LABEL>` | `schedule week`, `grades list`, `grades summary`, `attendance summary`, `attendance show`, `exams list` | Read the named semester instead of the current one. |

`--semester` matches the SIMASTER semester label, ignoring case, extra
spaces, and a leading `Semester` (`"Gasal 2024/2025"` matches `Semester Gasal
2024/2025`). An unknown label fails with `NOT_FOUND` and lists the available
labels. `schedule today` always reads the current semester.

## Output rules

- Human output is a table or short labeled block on a TTY, plain text without color or animation otherwise.
- JSON is emitted only when `--json` is passed; the CLI never auto-switches because stdout is a pipe.
- Data goes to stdout; diagnostics, progress, warnings, and logs go to stderr. A successful JSON invocation writes exactly one document.
- Human output may change between minor releases; JSON field names and types are the contract, key order is not. JSON never contains ANSI escapes.
- `NO_COLOR` disables color in human output; `RUST_LOG` never changes command output.

## JSON envelope

```json
{
  "schema_version": 1,
  "data": {},
  "meta": {
    "fetched_at": "<RFC 3339 timestamp>",
    "source": "ugm-id",
    "warnings": []
  }
}
```

`schema_version` increments on a breaking envelope or field change. `data` is the payload. `meta.fetched_at` is `null` when no fetch occurred. `meta.source` is `ugm-id`, `vnext-gateway`, `web`, or `local`. `meta.warnings` is always present and contains redacted strings. `doctor --json` is the exception: a local diagnostic with `data` and `meta.generated_at_unix`.

For `auth login --json` and `auth status --json`, `data` contains:

| Field | Values |
|---|---|
| `status` | `signed_in`, `signed_out`, or `expired` |
| `provider` | `ugm-id`, `web`, or null |
| `username` | String or null |
| `scopes` | Array of scope strings |
| `expires_at_unix` | Unix seconds or null |
| `storage` | `keyring` or `file` |

For `auth logout --json`, `data.removed` is true if a credential was removed.
Login uses source `ugm-id` or `web`. Status and logout use source `local`. All three
currently use null for `meta.fetched_at`. A missing or locally expired browser session
is a successful status read. Auth errors leave stdout empty.

For `whoami --json`, `data` contains `username`, `email`, `name`, `given_name`,
`family_name`, `picture`, and `provider` from UGM ID `/api/me`. For
`profile show --json`, `data` contains `user_id`, `username`, `email`,
`nama_lengkap`, `user_tipe_id`, `user_tipe`, `user_identitas_id`,
`user_identitas`, `user_identitas_nomor`, `is_blacklist`, `total_attributes`,
and `attributes` from UGM ID `/user/me`. Both set `meta.source` to `ugm-id`
and `meta.fetched_at` to an RFC 3339 UTC timestamp, never print a token, and
fail with `UPSTREAM_CHANGED` (exit 5) if required fields are missing or the
upstream status is unexpected.

Semester-scoped read commands cover the current semester unless
`--semester` is given. For `schedule today --json` and
`schedule week --json`, `data` is an array of class sessions with
`course_code`, `course_name`, `class`, `day` (English weekday, e.g. `Monday`),
`time` (`HH:MM-HH:MM`), `room`, and `lecturer` (several lecturers joined by
`; `). A course that meets twice a week yields two sessions; a course with no
scheduled sessions (thesis, internship) yields none.

For `grades list --json`, `data` is an array of objects with `semester` (the
SIMASTER label, e.g. `Semester Gasal 2024/2025`), `course_code`,
`course_name`, `credits`, and nullable `grade` and `grade_point` (both `null`
until the grade is published). For `grades summary --json`, `data` is an
object with `semester`, `semester_grade_points`, `semester_credits`, `ips`,
`cumulative_grade_points`, `cumulative_credits`, and `ipk`, as printed under
the semester's grades; each group of three is `null` while SIMASTER prints it
empty.

For `attendance summary --json`, `data` is an array of objects with
`course_code`, `course_name`, `attended`, `total`, and `percentage`; courses
with no recorded meetings are omitted. For `attendance show <course-code>
--json`, `data` is one object with those fields plus `class` and `meetings`,
an array of objects with `meeting`, `date` (`YYYY-MM-DD`), `time`
(`HH:MM-HH:MM`), `room`, `status`, `method`, `check_in`, and `note`.
`status` is `present`, `excused`, `removed` (taken off by the lecturer), or
`not_recorded`; `present` and `excused` meetings add up to `attended`.
`not_recorded` covers both an absence and a meeting that did not count toward
`total`, which SIMASTER does not distinguish. `method` is `qr`, `lecturer`, or
`admin` for `present` meetings and `null` otherwise; `check_in` (`HH:MM`) and
`note` are nullable. A course code that is not in the semester, or has no
recorded meetings, fails with `NOT_FOUND`.

For `transcript show --json`, `data` is an object with `credits`,
`grade_points`, and `ipk` (from the transcript's IPK line, `null` when it is
empty) and `courses`, an array of objects with `course_code`, `course_name`,
`credits`, and nullable `grade`. The transcript covers all semesters and has
no `--semester` flag.

For `exams list --json`, `data` is an array of objects with `course_code`,
`course_name`, `class`, `kind` (`UTS` midterm or `UAS` final), `date`
(`YYYY-MM-DD`), `time` (`HH:MM-HH:MM`), `room`, and nullable `seat`; courses
without a scheduled exam are omitted. A page missing either the midterm or the
final section fails with `UPSTREAM_CHANGED`.

All read commands use the web session adapter (`meta.source = "web"`) when
a web session cookie is stored. When only an official UGM ID access token is
stored, `schedule today` falls back to the experimental vNext gateway adapter
(`meta.source = "vnext-gateway"`, with a warning in `meta.warnings`), while
every other read command returns `NOT_IMPLEMENTED` (exit 1) until its
upstream contract is established. Missing fields, changed HTML tables,
unknown attendance statuses, or unexpected statuses return
`UPSTREAM_CHANGED` (exit 5).

## Exit codes

| Exit code | Meaning | Used now |
|---:|---|---|
| 0 | Success. | Yes. |
| 1 | Generic failure, configuration/IO error, not found, or not implemented. | Yes. |
| 2 | Usage error from argument parsing. | Yes, clap default. |
| 3 | Authentication required, expired, or failed. | Yes, login failures. |
| 4 | Network failure or rate limit. | Yes. |
| 5 | Upstream contract changed. | Yes. |
| 6 | Forbidden or permission denied. | Yes. |

Changing an exit code requires an RFC; a command must not return 0 after a failed operation.

## Error codes

| Code | Meaning | Exit code |
|---|---|---:|
| `AUTH_REQUIRED` | No usable session; the user must sign in. | 3 |
| `AUTH_EXPIRED` | The session or token expired and could not be refreshed. | 3 |
| `AUTH_FAILED` | Credentials rejected, MFA failed, or account inactive. | 3 |
| `NETWORK` | Timeout, DNS, TLS, or connection failure. | 4 |
| `RATE_LIMITED` | The upstream asked the client to slow down. | 4 |
| `UPSTREAM_CHANGED` | The response shape or status no longer matches the fixture. | 5 |
| `NOT_FOUND` | The requested resource does not exist for this account. | 1 |
| `PERMISSION_DENIED` | The server refused the operation. | 6 |
| `NOT_IMPLEMENTED` | The command exists but its behavior has not landed. | 1 |
| `CONFIG` | Missing or invalid configuration. | 1 |
| `IO` | A local file, keyring, or stdout operation failed. | 1 |
| `INTERNAL` | An unexpected internal failure. | 1 |

Typed errors print to stderr. Auth failures include their error code in the message. A JSON error shape is not emitted yet; when added, the code remains the contract and the message is redacted.

## Configuration and environment

Precedence, highest first: command-line flags; `SIMASTER_*` environment variables plus `RUST_LOG`, `NO_COLOR`, and `RUST_BACKTRACE`; the user config file in the platform config directory; built-in defaults. There is no project-local configuration, `.env` loading, or secret file; a checkout must never supply credentials. Invalid config is a `CONFIG` error, not a silent fallback.

| Variable | Status | Purpose |
|---|---|---|
| `SIMASTER_CLIENT_ID` | available | Registered UGM ID public/native client ID. Required for login. |
| `RUST_LOG` | available | Log filter; overrides `--verbose`. |
| `NO_COLOR` | available | Disable color in human output. |

For SIMASTER logs, precedence is `RUST_LOG` > `--verbose` > default `warn`. A public/native client uses `token_endpoint_auth_method=none`.

## Help, completions, and versioning

`--help` exits 0; `--version` prints `simaster <semver>` and exits 0. Current help is the clap default: summary, flags, and subcommands. When a command lands, its help adds examples, related commands, environment variables, and exit codes; help text is not a stable machine interface.

`simaster completions bash|zsh|fish|powershell|elvish` generates from the live command tree and is never hand-edited. The project follows Semantic Versioning; before 1.0, minor releases may contain breaking changes. `schema_version` versions independently of the crate: an optional field is non-breaking, while removing a field, changing a type, or changing an exit code is breaking. Experimental commands are marked `experimental` here and in `--help`.

## Agent contract

- Pass `--json` where supported and parse stdout; diagnostics go to stderr.
- Use the exit code and error code, not message text, for control flow.
- Do not assume a prompt; avoid commands that can prompt. Browser login needs a human for CAS/SSO and consent.
- Do not request, print, store, or transmit passwords, cookies, tokens, authorization codes, or student data.
- The CLI is read-only. A future write requires `--allow-write`, supports `--dry-run`, and requires confirmation unless `--yes` is given.
- Do not retry `UPSTREAM_CHANGED` or `PERMISSION_DENIED` without changing the request.
