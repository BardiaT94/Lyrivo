#!/bin/sh
# Clippy for Windows on this computer. Needs mingw-w64 and the Rust target
# x86_64-pc-windows-gnu; nothing is linked.
set -e
cd "$(dirname "$0")/.."
exec cargo clippy --target x86_64-pc-windows-gnu --workspace --all-targets "$@" -- -D warnings
