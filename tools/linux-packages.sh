#!/bin/sh
# Lyrivo's packages for Linux, from the folder that is in a release's lyrivo-linux-x86_64.tar.gz:
#
#     tools/linux-packages.sh FOLDER VERSION OUT
#         lyrivo_VERSION_amd64.deb       Debian, Ubuntu, Mint (needs dpkg-deb)
#         lyrivo-VERSION-1.x86_64.rpm    Fedora (needs rpmbuild)
#     DESTDIR=DIR tools/linux-packages.sh FOLDER
#         only puts the files where they belong, for the package of Arch
set -eu
from=$(readlink -f "$1")
root=$(dirname "$(dirname "$(readlink -f "$0")")")
id=io.github.bardiat94.Lyrivo

tree() {
    install -Dm755 "$from/lyrivo" "$1/usr/bin/lyrivo"
    install -Dm755 "$from/lyrivo-sign-in" "$1/usr/bin/lyrivo-sign-in"
    install -Dm644 "$root/packaging/linux/$id.desktop" "$1/usr/share/applications/$id.desktop"
    install -Dm644 "$root/packaging/linux/$id.metainfo.xml" "$1/usr/share/metainfo/$id.metainfo.xml"
    for size in 16 24 32 48 64 128 256 512; do
        install -Dm644 "$from/icons/$size.png" "$1/usr/share/icons/hicolor/${size}x$size/apps/$id.png"
    done
    install -Dm644 "$from/icons/lyrivo-symbolic.svg" "$1/usr/share/icons/hicolor/symbolic/apps/$id-symbolic.svg"
    install -Dm644 "$from/LICENSE" "$1/usr/share/licenses/lyrivo/LICENSE"
    install -Dm644 "$from/THIRD-PARTY-NOTICES.md" "$1/usr/share/licenses/lyrivo/THIRD-PARTY-NOTICES.md"
}

if [ -n "${DESTDIR:-}" ]; then
    tree "$DESTDIR"
    exit 0
fi
version=$2
mkdir -p "$3"
out=$(readlink -f "$3")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

deb=$work/deb
tree "$deb"
mkdir -p "$deb/usr/share/doc/lyrivo" "$deb/DEBIAN"
mv "$deb/usr/share/licenses/lyrivo/LICENSE" "$deb/usr/share/doc/lyrivo/copyright"
mv "$deb/usr/share/licenses/lyrivo/THIRD-PARTY-NOTICES.md" "$deb/usr/share/doc/lyrivo/"
rm -r "$deb/usr/share/licenses"
# Built on Ubuntu 24.04, so no older C library will do. What a window needs is loaded while it runs.
cat > "$deb/DEBIAN/control" <<EOF
Package: lyrivo
Version: $version
Architecture: amd64
Maintainer: BardiaT94 <BardiaT94@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= 2.39), libasound2t64 | libasound2, libdbus-1-3, libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libsoup-3.0-0, libegl1, libgl1, libxkbcommon0
Recommends: libwayland-client0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0, xdg-utils
Suggests: gnome-keyring
Section: sound
Priority: optional
Homepage: https://github.com/BardiaT94/Lyrivo
Description: Music player with the lyrics at its center
 Lyrivo plays from YouTube Music with your own account. The words of a song
 light up as they are sung, also in another language, and the seek bar is made
 of the song's own lines. It has no connection to Google or YouTube.
EOF
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/lyrivo_${version}_amd64.deb"

rpm=$work/rpm
mkdir -p "$rpm/SOURCES" "$rpm/SPECS"
tree "$rpm/SOURCES/root"
# Libraries by the files they are in: the names of the packages do not matter then.
cat > "$rpm/SPECS/lyrivo.spec" <<EOF
%global debug_package %{nil}
%global __os_install_post %{nil}
%define _build_id_links none
Name: lyrivo
Version: $version
Release: 1
Summary: Music player with the lyrics at its center
License: GPL-3.0-or-later
URL: https://github.com/BardiaT94/Lyrivo
AutoReqProv: no
Requires: libc.so.6(GLIBC_2.39)(64bit), libasound.so.2()(64bit), libdbus-1.so.3()(64bit), libwebkit2gtk-4.1.so.0()(64bit), libgtk-3.so.0()(64bit), libsoup-3.0.so.0()(64bit), libEGL.so.1()(64bit), libGL.so.1()(64bit), libxkbcommon.so.0()(64bit)
Recommends: libwayland-client.so.0()(64bit), libwayland-egl.so.1()(64bit), libX11.so.6()(64bit), libXcursor.so.1()(64bit), libXi.so.6()(64bit), libxkbcommon-x11.so.0()(64bit), /usr/bin/xdg-open

%description
Lyrivo plays from YouTube Music with your own account. The words of a song
light up as they are sung, also in another language, and the seek bar is made
of the song's own lines. It has no connection to Google or YouTube.

%install
mkdir -p %{buildroot}
cp -a %{_sourcedir}/root/. %{buildroot}/

%files
/usr/bin/lyrivo
/usr/bin/lyrivo-sign-in
/usr/share/applications/$id.desktop
/usr/share/metainfo/$id.metainfo.xml
/usr/share/icons/hicolor/*/apps/$id*
%license /usr/share/licenses/lyrivo/LICENSE
%license /usr/share/licenses/lyrivo/THIRD-PARTY-NOTICES.md
EOF
rpmbuild --quiet -bb --define "_topdir $rpm" --target x86_64-linux "$rpm/SPECS/lyrivo.spec"
cp "$rpm"/RPMS/x86_64/lyrivo-*.rpm "$out/lyrivo-$version-1.x86_64.rpm"
(cd "$out" && sha256sum "lyrivo_${version}_amd64.deb" "lyrivo-$version-1.x86_64.rpm" | tee SHA256SUMS)
