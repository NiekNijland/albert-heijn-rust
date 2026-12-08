# Contributing

Contributions are welcome. Before opening a pull request run `scripts/check.sh` (set `FULL=1` for the coverage gate); see [docs/testing.md](docs/testing.md).

- Include a regression test for every bug fix and update the Markdown examples when the public API changes.
- Follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/). Public types implement `Debug`, every public item has a doc comment and fallible operations return `albert_heijn::Error` instead of panicking.
- No `unwrap`, `expect`, `panic!` or `#[allow]` in library code. Where a lint is wrong for one spot use `#[expect(lint, reason = "...")]`.
- Keep `Cargo.lock` committed so CI is reproducible.
- Writes must stay single-attempt: never add a retry to a basket or favourite-list change.
- The GraphQL documents in `src/queries.rs` are a contract with AH: change a selection set only after validating it live, and update the fixtures and `golden/` files together.
- Never commit real tokens, authorization codes, refresh tokens, receipts, addresses or account data. Fixtures hold public captures only.
- Error messages must never contain tokens, codes, response bodies or URL query strings.
- Do not add comments beyond doc comments, and no em-dashes in text.
