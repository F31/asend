#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

FILE_BYTES="${BASELINE_FILE_BYTES:-16777216}"
MESSAGES="${BASELINE_MESSAGES:-20}"
ROUNDS="${BASELINE_ROUNDS:-1}"
BLOCK_BYTES="${BASELINE_BLOCK_BYTES:-65536}"
SAMPLE_MS="${BASELINE_SAMPLE_MS:-10}"

echo "rustc: $(rustc --version)"
echo "cargo: $(cargo --version)"

# Pagination query count / allocation and read memory baseline.
cargo test -p asend-store-sqlite --test storage_pagination_queue --locked --offline
cargo test -p asend-store-sqlite --test baseline_pagination --locked --offline -- --nocapture

# Concurrent budget reclamation baseline.
cargo test -p asend-core --test arc06_runtime --locked --offline

# Exit drain, forced timeout and port-release baseline.
cargo test -p asend-desktop --test arc07_http_lifecycle --locked --offline

# Large-file transfer steady RSS and message latency baseline.
cargo build --release -p asend-bench --locked --offline
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
"$TARGET_DIR/release/asend-bench" m0-accept \
  --file-bytes "$FILE_BYTES" \
  --messages "$MESSAGES" \
  --rounds "$ROUNDS" \
  --block-bytes "$BLOCK_BYTES" \
  --sample-ms "$SAMPLE_MS"
