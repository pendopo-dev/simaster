default: check

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

clippy:
    cargo clippy --all-targets --all-features -- -D warnings

test:
    cargo test --all-features

doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features

check: fmt-check clippy test doc site

# Lint the OpenAPI spec and the TypeScript, check formatting, then typecheck and build the docs site.
site: api-lint
    bun fmt --check
    bun lint
    bun run --cwd apps/docs check
    bun run --cwd apps/docs build

run *args:
    cargo run -- {{args}}

deny:
    cargo deny check

audit:
    cargo audit

# Lint the SIMASTER web OpenAPI document (issue #51).
api-lint:
    bun run api-lint

jscpd:
    bun run jscpd

docs-dev:
    bun run --cwd apps/docs dev
