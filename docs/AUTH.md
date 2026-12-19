# Authentication

## Web login from the CLI

```bash
simaster auth login --username <ugm-username>
simaster auth status --json
simaster auth logout
```

Web login checks the saved cookie against SIMASTER before prompting. Omit
`--username` to reuse the saved account or enter a username at the prompt.
A fresh login reads the password with terminal echo disabled, or from stdin
when `--username <user> --password-stdin` is passed for non-interactive use.
If direct login doesn't establish a session, the CLI can try UGM CAS;
credentials that CAS rejects fail as an authentication error (exit 3). HTTP
clients use the platform TLS stack (`native-tls`) so UGM's SSO TLS 1.2 CBC
cipher suites work cleanly. When SIMASTER presents a CAPTCHA, the challenge is
saved to a temp file, opened in a local viewer, and answered at the terminal
prompt. Every answer goes back in the same HTTP session that fetched the
challenge; the portal allows up to five challenges per login.

The web route evidence is in the [SIMASTER web OpenAPI reference](openapi/simaster-web/openapi.yaml).
Web login and session reuse are **unverified** against live UGM for this
implementation. Local tests simulate direct login, CAS, CAPTCHA, and session reuse.

## Local sessions

The CLI stores the web session cookie and username in a user-private `0600`
file under the platform config directory (`sessions/web.json`, inside a `0700`
`sessions/` directory on Unix). `auth status` reads the local record and
reports `"storage": "file"` in JSON output. `auth logout` deletes the local
session file.

OAuth/OIDC support is deferred to M5 (for user-supplied credentials on KKN
attendance workflows; see [#87](https://github.com/pendopo-dev/simaster/issues/87)
and [ADR 0002](adr/0002-auth-strategy.md)).
