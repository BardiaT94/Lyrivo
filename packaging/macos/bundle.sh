#!/bin/sh
# Makes Lyrivo.app in the folder given: bundle.sh VERSION OUT BINARIES...
# With the folders of two builds, one for each kind of processor, the app runs on both.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
version=$1
out=$2
shift 2
app=$out/Lyrivo.app

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
cp "$here/Lyrivo.icns" "$app/Contents/Resources/"
for f in lyrivo lyrivo-sign-in; do
    parts=
    for dir in "$@"; do parts="$parts $dir/$f"; done
    # shellcheck disable=SC2086
    lipo -create $parts -output "$app/Contents/MacOS/$f"
done
plutil -lint "$app/Contents/Info.plist"
# Signed without a paid account: macOS then asks once whether to open it.
codesign --force --sign - "$app/Contents/MacOS/lyrivo-sign-in"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
