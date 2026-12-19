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

# Lint the OpenAPI spec, then typecheck and build the docs site.
site: api-lint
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
    bunx @redocly/cli@2.77.0 lint --config openapi/redocly.yaml openapi/simaster-web/openapi.yaml

docs-dev:
    bun run --cwd apps/docs dev
