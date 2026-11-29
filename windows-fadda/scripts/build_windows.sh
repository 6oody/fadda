#!/usr/bin/env bash
set -euo pipefail

echo "=== [1/4] Running all Rust host unit & gate tests (P0-P5, G5, G7) ==="
cargo test --workspace

echo "=== [2/4] Verifying compile-time isolation (fadda-ai & fadda-netref have NO fadda-exec dep) ==="
if cargo tree -p fadda-ai | grep -q "fadda-exec"; then
  echo "FAIL: fadda-ai depends on fadda-exec!" >&2
  exit 1
fi
if cargo tree -p fadda-netref | grep -q "fadda-exec"; then
  echo "FAIL: fadda-netref depends on fadda-exec!" >&2
  exit 1
fi
echo "Isolation check PASS."

echo "=== [3/4] Cross-compiling Windows x86_64-pc-windows-gnu release binary ==="
cargo build --release --target x86_64-pc-windows-gnu

EXE="target/x86_64-pc-windows-gnu/release/fadda.exe"
ls -lh "$EXE"
echo "=== [4/4] Build complete: $EXE ==="
