#!/usr/bin/env bash
# Builds the Rust helper for one target and places it where the extension
# looks for it: extension/bin/<node platform>-<node arch>/os20-sidecar[.exe].
#
#   scripts/build-sidecar.sh                         # this machine
#   scripts/build-sidecar.sh x86_64-pc-windows-msvc  # a cross target
set -euo pipefail
cd "$(dirname "$0")/.."

target="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
case "$target" in
  x86_64-unknown-linux-gnu)  dir=linux-x64 ;;
  aarch64-unknown-linux-gnu) dir=linux-arm64 ;;
  x86_64-apple-darwin)       dir=darwin-x64 ;;
  aarch64-apple-darwin)      dir=darwin-arm64 ;;
  x86_64-pc-windows-msvc)    dir=win32-x64 ;;
  aarch64-pc-windows-msvc)   dir=win32-arm64 ;;
  *) echo "unsupported target $target" >&2; exit 1 ;;
esac
exe=os20-sidecar; [[ "$target" == *windows* ]] && exe=os20-sidecar.exe

cargo build --release --locked -p os20-sidecar --target "$target"
mkdir -p "extension/bin/$dir"
cp "target/$target/release/$exe" "extension/bin/$dir/$exe"
echo "extension/bin/$dir/$exe"
