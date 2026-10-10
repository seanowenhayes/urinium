#!/usr/bin/env bash
# Build the web version of Urinium into ./web
#
# Uses macroquad's standard wasm path: a raw wasm32-unknown-unknown binary loaded
# by mq_js_bundle.js. No wasm-bindgen step is involved.
set -euo pipefail

cd "$(dirname "$0")"

PROFILE="${1:-release}"

echo "==> Building urinium for wasm32-unknown-unknown ($PROFILE)"
if [ "$PROFILE" = "release" ]; then
    cargo build --target wasm32-unknown-unknown --release --bin urinium
    WASM=target/wasm32-unknown-unknown/release/urinium.wasm
else
    cargo build --target wasm32-unknown-unknown --bin urinium
    WASM=target/wasm32-unknown-unknown/debug/urinium.wasm
fi

echo "==> Copying $WASM -> web/urinium.wasm"
cp "$WASM" web/urinium.wasm

# The loader is vendored so the page works offline; refresh from the macroquad
# crate that this project actually builds against.
BUNDLE=$(find "$HOME/.cargo/registry/src" -path '*macroquad-0.4*/js/mq_js_bundle.js' | head -n1 || true)
if [ -n "${BUNDLE:-}" ]; then
    echo "==> Refreshing web/mq_js_bundle.js from $BUNDLE"
    cp "$BUNDLE" web/mq_js_bundle.js
fi

echo "==> Done. Serve with: (cd web && python3 -m http.server 8123)"
