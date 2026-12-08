#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

step() { printf '\n==> %s\n' "$1"; }

step "fmt";        cargo fmt --all --check
step "clippy";     cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
step "clippy-default";  cargo clippy --workspace --lib --bins --locked -- -D warnings
step "tests";      cargo nextest run --workspace --all-features --locked
step "doctests";   cargo test --workspace --doc --all-features --locked
step "docs";       RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
step "deny";       cargo deny check
step "machete";    cargo machete
step "typos";      typos

if [ "${FULL:-0}" = "1" ]; then
  step "coverage";   cargo llvm-cov nextest --workspace --all-features --locked --fail-under-lines 85
  if [ "${SEMVER:-0}" = "1" ]; then step "semver"; cargo semver-checks; fi
fi

printf '\nall gates green\n'
