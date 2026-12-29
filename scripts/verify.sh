#!/bin/sh
set -eu
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node --test scripts/test_portal_cache.mjs
sh -n portal-start
if [ "${1:-}" = "--browser" ]; then
  out=$(mktemp -d)
  cargo run --locked --quiet -- --demo site "$out" --once
  node tests/browser.cjs "$out"
fi
