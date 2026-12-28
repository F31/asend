#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

echo "rustc: $(rustc --version)"
echo "cargo: $(cargo --version)"

# Locked, offline workspace checks and architecture tests.
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test -p asend-core --test architecture --locked --offline
bash scripts/tests/dual-machine-acceptance-test.sh

# Independent feature builds: do not build the whole workspace here, because
# workspace feature unification would mask trimmed profiles.
cargo check -p asend-cli --no-default-features --features minimal --locked --offline
cargo check -p asend-cli --no-default-features --features messaging --locked --offline
cargo check -p asend-cli --no-default-features --features transfer --locked --offline
cargo check -p asend-cli --no-default-features --features headless --locked --offline
cargo check -p asend-desktop --no-default-features --features desktop --locked --offline
cargo check -p asend-mobile --no-default-features --features mobile --locked --offline

assert_tree_absent() {
  local tree="$1"
  shift
  local forbidden
  for forbidden in "$@"; do
    if grep -q "^${forbidden} v" <<<"$tree"; then
      echo "trimmed profile unexpectedly contains $forbidden" >&2
      exit 1
    fi
  done
}

minimal_tree="$(cargo tree -p asend-cli --no-default-features --features minimal --edges normal --offline --prefix none)"
assert_tree_absent "$minimal_tree" tokio tokio-rustls rustls rcgen x509-parser sha2 time rusqlite asend-store-sqlite

mobile_tree="$(cargo tree -p asend-mobile --no-default-features --features mobile --edges normal --offline --prefix none)"
assert_tree_absent "$mobile_tree" tokio tokio-rustls rustls rcgen x509-parser sha2 time
if ! grep -q '^rusqlite v' <<<"$mobile_tree"; then
  echo "mobile profile must retain the SQLite messaging adapter" >&2
  exit 1
fi

# Full regression suite.
cargo test --workspace --locked --offline --no-fail-fast

if command -v openspec >/dev/null 2>&1; then
  openspec validate --all --strict
else
  echo "openspec CLI not installed; strict validation NOT_RUN in this environment" >&2
fi
