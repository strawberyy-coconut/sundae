#!/usr/bin/env bash
# App-owned wasm build and static staging for Guestbook.
#
# Neither the library nor the web driver builds, stages, or serves apps (D80).
# This script is the whole "delivery" pipeline for this validation app:
#
#   cargo build --target wasm32-unknown-unknown -p guestbook-web
#   wasm-bindgen --target web --no-typescript --out-dir dist --out-name guestbook-web ...
#   copy the app-owned hosting files and static assets into dist/
#
# Usage: ./build.sh [--release]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
out="$here/dist"
profile="debug"
cargo_flags=()

if [[ "${1:-}" == "--release" ]]; then
  profile="release"
  cargo_flags+=("--release")
fi

cargo build --manifest-path "$root/Cargo.toml" -p guestbook-web \
  --target wasm32-unknown-unknown "${cargo_flags[@]}"

wasm="$root/target/wasm32-unknown-unknown/$profile/guestbook-web.wasm"

rm -rf "$out"
mkdir -p "$out/assets"
wasm-bindgen --target web --no-typescript \
  --out-dir "$out" --out-name guestbook-web "$wasm"
cp "$here/site/index.html" "$here/site/bootstrap.js" "$out/"
cp "$here/../app/assets/messages.json" "$here/../app/assets/stamp.png" "$out/assets/"

echo "staged $out:"
find "$out" -type f | sort | sed "s|^$out/|  |"
