#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."

# GPUI's render tree needs a larger WASM stack than the default.
RUSTFLAGS="-C link-arg=--stack-first -C link-arg=-zstack-size=8388608" \
  cargo build --release --target wasm32-unknown-unknown -p popmax-web
WASM="../../target/wasm32-unknown-unknown/release/popmax_web.wasm"

wasm-bindgen \
  "$WASM" \
  --out-dir www/wasm \
  --target web

echo "Generated bindings in crates/popmax-web/www/wasm"
