#!/bin/sh
# Checks the code for macOS on a Linux computer, as far as that goes: Rust and its lints.
# The C parts get empty outputs, which is enough because nothing is linked.
#
#     rustup target add aarch64-apple-darwin
#     tools/mac-check.sh
set -e
cd "$(dirname "$0")/.."
dir=$PWD/target/mac-check
mkdir -p "$dir"
cat > "$dir/cc" <<'CC'
#!/bin/sh
out=
while [ $# -gt 0 ]; do
    case "$1" in
        -o) out=$2; shift ;;
        --version | -v) echo "Apple clang version 16.0.0"; exit 0 ;;
    esac
    shift
done
[ -z "$out" ] || : > "$out"
CC
cat > "$dir/ar" <<'AR'
#!/bin/sh
for a in "$@"; do
    case "$a" in *.a) : > "$a"; exit 0 ;; esac
done
AR
chmod +x "$dir/cc" "$dir/ar"
export CC_aarch64_apple_darwin="$dir/cc" CXX_aarch64_apple_darwin="$dir/cc" AR_aarch64_apple_darwin="$dir/ar"
export RANLIB_aarch64_apple_darwin=true SDKROOT=/ CARGO_TARGET_DIR="$dir/target"
exec cargo clippy --target aarch64-apple-darwin --workspace "$@" -- -D warnings
