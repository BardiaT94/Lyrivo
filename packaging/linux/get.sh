#!/bin/sh
# Installs the newest Lyrivo for this user alone, or brings it up to date, on any Linux. Where there
# is apt, dnf or pacman, https://github.com/BardiaT94/lyrivo-packages is the better way.
#
#     curl -fsSL https://raw.githubusercontent.com/BardiaT94/Lyrivo/main/packaging/linux/get.sh | sh
#
# With `| sh -s -- --remove` it takes Lyrivo away again. The library and the settings stay.
set -eu

# All of it in a function: a download that breaks off half way runs nothing.
main() {
    repo=BardiaT94/Lyrivo
    file=lyrivo-linux-x86_64

    stop() {
        echo "Lyrivo: $1" >&2
        exit 1
    }
    root() {
        if [ "$(id -u)" = 0 ]; then "$@"; elif command -v sudo >/dev/null; then sudo "$@"; else stop "run this as root, then start again: $*"; fi
    }

    [ "$(uname -s)" = Linux ] || stop "this is for Linux. For other systems see https://github.com/$repo#install"
    [ "$(uname -m)" = x86_64 ] || stop "there is a Lyrivo for x86_64 only, and this computer is $(uname -m)."
    if [ "${1:-}" != --remove ] && [ -e /usr/bin/lyrivo ]; then stop "it is installed as a package here, and your package manager updates it."; fi
    for tool in curl tar; do command -v $tool >/dev/null || stop "$tool is needed. Install it, then start again."; done

    # Google's sign-in page is shown with this library.
    if [ "${1:-}" != --remove ] && ! PATH=$PATH:/sbin:/usr/sbin ldconfig -p | grep -q 'libwebkit2gtk-4\.1\.so'; then
        echo "Lyrivo needs WebKitGTK 4.1 for the sign-in page. Installing it with your package manager."
        if command -v apt-get >/dev/null; then root apt-get update && root apt-get install -y libwebkit2gtk-4.1-0
        elif command -v dnf >/dev/null; then root dnf install -y webkit2gtk4.1
        elif command -v pacman >/dev/null; then root pacman -S --needed --noconfirm webkit2gtk-4.1
        elif command -v zypper >/dev/null; then root zypper --non-interactive install libwebkit2gtk-4_1-0
        else stop "install WebKitGTK 4.1 with your package manager, then start again."
        fi || stop "WebKitGTK 4.1 could not be installed."
    fi

    # Not from GitHub's API, which answers only so many questions from one network.
    version=$(curl -fsSL "https://raw.githubusercontent.com/$repo/main/packaging/latest.json" | grep -o '"version": *"[0-9.]*"' | head -n 1 | cut -d '"' -f 4) || true
    [ -n "$version" ] || stop "GitHub did not say which version is the newest. Try again in a few minutes."
    tag=v$version

    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    echo "Downloading Lyrivo $version"
    curl -fL --progress-bar "https://github.com/$repo/releases/download/$tag/$file.tar.gz" -o "$dir/$file.tar.gz" || stop "the download did not work. Try again."
    tar -xzf "$dir/$file.tar.gz" -C "$dir"
    "$dir/$file/lyrivo" --version >/dev/null 2>&1 || stop "it does not run on this system, which may be too old. Ubuntu 24.04, Debian 13 and Fedora 40 are new enough."
    "$dir/$file/install.sh" "$@"
}

main "$@"
