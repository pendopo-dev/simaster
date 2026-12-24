# Security policy

`simaster` handles credentials, session cookies, and student data.
Reports are welcome and handled privately.

## Supported versions

No release has been published yet. Unreleased `main` receives best-effort review with no support guarantee. Include the tested version or commit.

## Reporting a vulnerability

**Do not open a public issue, discussion, or pull request for a vulnerability.** Use [GitHub Security Advisories](https://github.com/pendopo-dev/simaster/security/advisories/new) with the affected version or commit, command, flag, platform, a minimal reproduction with secrets and personal data removed, the observed impact, and whether you can test a fix. If advisories are unavailable, contact a maintainer privately through the address on their GitHub profile. Do not include credentials in the first message.

## Response targets

Best-effort, not a contractual SLA: acknowledgement within 3 business days; assessment within 7 calendar days; fixes within 30 days for critical, 60 for high, and 90 for medium and low; an advisory within 90 days or after the fix ships. If a fix takes longer, the security maintainer explains the reason and the interim mitigation.

## Scope

| In scope                                                                                                | Out of scope                                                                              |
| ------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| Secret leakage in output, logs, errors, fixtures, or docs.                                              | UGM servers, SIMASTER, SSO, or the mobile app. Report those to UGM.                       |
| Auth bypass, session fixation, or a session leaking to another account.                                 | Social engineering, phishing, or physical access.                                         |
| Insecure storage, a plaintext fallback without warning, insecure defaults, or missing write safeguards. | Denial of service, flooding, brute force, or missing headers on a host we do not control. |
| Unintended IDOR or cross-account leakage in this CLI's code or fixtures.                                | Reports requiring another person's account, data, or credentials.                         |
| Reachable dependency or supply-chain issues.                                                            | CAPTCHA solving, MFA bypass, or rate-limit evasion.                                       |
| Documentation that could expose credentials or personal data.                                           |                                                                                           |

This project cannot authorize testing of UGM systems.

## Safe harbor

We will not pursue legal action or report a researcher for accidental, good-faith research that follows these rules: test only with your own account and data; do not access, modify, or retain another person's data; do not run denial-of-service, load, or brute-force tests; do not test UGM production beyond normal use of your own account; stop immediately on encountering another person's data and delete it; and give maintainers a reasonable chance to fix the issue before disclosure. This safe harbor covers this project's code only; UGM policy and the law still apply.

## Authorization and credential rules

- **No passwords in argv, no secrets in logs.** Read passwords from a prompt or stdin. Never log passwords, cookies, CAPTCHA answers, or full response bodies; redact errors.
- **One local session file, no reuse.** The session lives in the user config directory, in a `0700` folder and a `0600` file on Unix, and never in a project directory. A checkout has no credential file, and a session belongs to one person.
- **Saving a password is opt-in.** Only `simaster auth login --save-password` stores one, for the user's own account, unencrypted, in the same directory and with the same permissions as the session. The command says it is unencrypted, output never contains it, and `simaster auth logout` deletes it.
- **Delegated KKN checkpoint check-in requires explicit targets and consent.** SIMASTER's vNext checkpoint service accepts a target username in the request path with one operator's OAuth token. `simaster kkn status` and `simaster kkn check-in` expose this explicitly through command-line usernames or `--all`, which means everyone in the user's own `kkn.json`; with neither, they act only for the operator. The operator must have each person's consent. Only the operator signs in (with an in-memory token that is never saved), other people's credentials are never stored, and `kkn check-in` lists every target username and checkpoint for confirmation before sending unless `--yes` is given.

## Upstream risk

SIMASTER web behavior is `unverified` and `live-tested: no` until an authorized test is recorded. Contract tests use sanitized fixtures and local mock servers and never contact production; a scheduled canary may detect drift with a maintainer's own account and fails with `UPSTREAM_CHANGED`. The CLI is read-only by default. Every write command refuses to run without `--allow-write`, offers `--dry-run`, and asks for confirmation unless `--yes` is given. Do not bypass CAPTCHA, MFA, rate limits, or authorization.

## Disclosure timeline

1. Report received privately.
2. Acknowledgement within 3 business days; triage and severity within 7 days.
3. Fix or mitigation by severity, with updates every 14 days for critical and
   high issues.
4. Advisory after the fix ships or after 90 days, whichever comes first, with
   credit unless the reporter asks to remain anonymous.

The security maintainer coordinates with UGM when an issue involves a UGM system and will not publish details that could enable abuse.

## Security maintainers

The role and assignment are in [`GOVERNANCE.md`](GOVERNANCE.md). Until one is confirmed, the maintainers in `CODEOWNERS` receive reports and escalate privately. A maintainer with a conflict of interest recuses themselves.
