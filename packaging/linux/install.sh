#!/bin/sh
# Installs Lyrivo for this user, without root: the program in ~/.local/bin, its icon and its
# entry in the menu of programs. `install.sh --remove` takes them away again and leaves your
# library and settings.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
id=io.github.bardiat94.Lyrivo
bin=${LYRIVO_BIN:-$HOME/.local/bin}
share=${XDG_DATA_HOME:-$HOME/.local/share}
sizes="16 24 32 48 64 128 256 512"

refresh() {
    # Desktops find new entries by themselves; these only make it quicker.
    if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$share/applications" || true; fi
    if command -v gtk-update-icon-cache >/dev/null; then gtk-update-icon-cache -qtf "$share/icons/hicolor" 2>/dev/null || true; fi
}

if [ "${1:-}" = "--remove" ]; then
    rm -f "$bin/lyrivo" "$bin/lyrivo-sign-in" "$share/applications/$id.desktop"
    for s in $sizes; do rm -f "$share/icons/hicolor/${s}x$s/apps/$id.png"; done
    rm -f "$share/icons/hicolor/symbolic/apps/$id-symbolic.svg"
    refresh
    echo "Lyrivo is removed. Your library is still in $share/lyrivo."
    exit 0
fi

# Beside this script in a download, or built from the source two folders up.
if [ -x "$here/lyrivo" ]; then
    from=$here
    icons=$here/icons
else
    root=$(cd "$here/../.." && pwd)
    from=${CARGO_TARGET_DIR:-$root/target}/release
    icons=$root/crates/app/assets/icon
    if [ "${1:-}" != "--built" ]; then (cd "$root" && cargo build --release --locked -p lyrivo -p sign-in); fi
fi

mkdir -p "$bin" "$share/applications"
for f in lyrivo lyrivo-sign-in; do
    # A new file under the old name: a Lyrivo that is running keeps its own.
    install -m 755 "$from/$f" "$bin/.$f.new"
    mv -f "$bin/.$f.new" "$bin/$f"
done
for s in $sizes; do install -D -m 644 "$icons/$s.png" "$share/icons/hicolor/${s}x$s/apps/$id.png"; done
# For the tray: bars color this one themselves.
install -D -m 644 "$icons/lyrivo-symbolic.svg" "$share/icons/hicolor/symbolic/apps/$id-symbolic.svg"
# The menu of programs does not always look into ~/.local/bin.
sed "s|^Exec=.*|Exec=\"$bin/lyrivo\"|" "$here/$id.desktop" > "$share/applications/$id.desktop"
refresh

echo "Lyrivo is installed. Find it in your menu of programs, or start it with: $bin/lyrivo"
if [ -n "$(command -v pgrep || true)" ] && pgrep -x lyrivo >/dev/null; then
    echo "An older Lyrivo is still running. Choose Exit in its tray menu, then start it again."
fi
