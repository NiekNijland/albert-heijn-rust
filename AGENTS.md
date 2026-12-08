# AGENTS.md

Async Rust client for Albert Heijn's mobile API (`api.ah.nl`) and public website. Repository: `https://github.com/NiekNijland/albert-heijn-rust`. It shares behaviour, error reasons, validation bounds and the `golden/` files with the PHP and Go packages of this family.

- Run `scripts/check.sh` (`FULL=1` adds the coverage floor of 85% lines). It must exit 0 with zero findings. The MSRV (1.89) is declared in `Cargo.toml`, `clippy.toml` and `.github/workflows/ci.yml`; change all three together.
- Lints are strict (see `Cargo.toml`, `clippy.toml`). No `#[allow]`; use `#[expect(lint, reason = "...")]` sparingly. No `unwrap`, `expect`, `panic!` or indexing in library code.
- Every API request goes through `api::ApiClient` and `api::HttpApi`: token handling, the path allow-list, retries, `Retry-After`, GraphQL error mapping. Never bypass them and never add a generic "send arbitrary GraphQL" or "fetch any URL" method.
- Reads retry (`read_attempts`, clamped to 1-3). Writes (basket, favourite lists) are sent once and never replayed; failures set `outcome_unknown`. A 401 invalidates the exact token and refreshes once for reads only.
- There is no checkout, payment, order placement or delivery booking, and none must be added. `delivery()` is read-only.
- The GraphQL documents live in `src/queries.rs` and are validated live; their selection sets are a contract. Lookups by id use `ApiClient::lookup`: `data: null` is `not_found`.
- The website scraper is best effort (AH answers 403). Website URLs are allow-listed to `https://www.ah.nl` and the sections in `website/client.rs`; the curl configuration goes on stdin, never in argv.
- Offline tests only through `testing::FakeClient`. Live tests in `tests/live.rs` are `#[ignore]` and need `AH_LIVE_TESTS=1`; they read public data and send mutations only with the root field skipped. Never request or store real credentials; never read `.env` files.
- `golden/` is canonical JSON (declared key order, 2-space indent, unescaped slashes and unicode, trailing newline), byte-identical across the three packages. Regenerate with `UPDATE_GOLDEN=1 cargo test --all-features --test suite golden` only for an intended change.
- Fixtures are public captures in `tests/fixtures/`; never commit tokens, codes or personal data.
- No comments beyond doc comments, no em-dashes.
