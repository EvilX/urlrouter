#!/usr/bin/env bash
# Builds the deb for the Ubuntu release it runs on (24.04, 26.04).
# Result: target/deb. Library dependencies come from dpkg-shlibdeps.
# Needs: cargo (from rustup: Ubuntu's Rust is too old), build-essential,
# pkg-config, libgtk-4-dev, libadwaita-1-dev, dpkg-dev, dbus,
# desktop-file-utils, appstream.
set -euo pipefail
cd "$(dirname "$0")/.."

NAME=urlrouter
APP_ID=dev.urlrouter.UrlRouter
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The Ubuntu release is part of the version, so that a system upgrade replaces
# the package with the one built for the new release.
# A subshell, because os-release has a NAME of its own.
DISTRO=$(. /etc/os-release && echo "$ID$VERSION_ID")
DEB_VERSION="$VERSION-1~$DISTRO"
ARCH=$(dpkg --print-architecture)
OUT=$PWD/target/deb
ROOT=$OUT/root
# CI restores target/ from its cache: drop packages of earlier versions.
rm -rf "$ROOT" "$OUT"/*.deb
mkdir -p "$ROOT/DEBIAN"

cargo build --release --locked
cargo test --release --locked

install -Dm0755 target/release/$NAME "$ROOT/usr/bin/$NAME"
strip --strip-unneeded "$ROOT/usr/bin/$NAME"
install -Dm0644 data/$APP_ID.desktop "$ROOT/usr/share/applications/$APP_ID.desktop"
install -Dm0644 data/$APP_ID.Tray.desktop "$ROOT/etc/xdg/autostart/$APP_ID.Tray.desktop"
install -Dm0644 data/$APP_ID.metainfo.xml "$ROOT/usr/share/metainfo/$APP_ID.metainfo.xml"
install -Dm0644 data/$APP_ID.svg "$ROOT/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm0644 data/$APP_ID-symbolic.svg "$ROOT/usr/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg"
install -Dm0644 LICENSE "$ROOT/usr/share/doc/$NAME/copyright"
install -Dm0644 README.md "$ROOT/usr/share/doc/$NAME/README.md"
echo "/etc/xdg/autostart/$APP_ID.Tray.desktop" > "$ROOT/DEBIAN/conffiles"

desktop-file-validate "$ROOT/usr/share/applications/$APP_ID.desktop"
desktop-file-validate "$ROOT/etc/xdg/autostart/$APP_ID.Tray.desktop"
appstreamcli validate --no-net "$ROOT/usr/share/metainfo/$APP_ID.metainfo.xml"

# dpkg-shlibdeps insists on a debian/control in the current directory.
SHLIBS_TMP=$(mktemp -d)
trap 'rm -rf "$SHLIBS_TMP"' EXIT
mkdir -p "$SHLIBS_TMP/debian"
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$NAME" "$NAME" > "$SHLIBS_TMP/debian/control"
DEPENDS=$(cd "$SHLIBS_TMP" && dpkg-shlibdeps -O "$ROOT/usr/bin/$NAME" | sed -n 's/^shlibs:Depends=//p')

SIZE=$(du -sk --exclude=DEBIAN "$ROOT" | cut -f1)
cat > "$ROOT/DEBIAN/control" <<END
Package: $NAME
Version: $DEB_VERSION
Architecture: $ARCH
Maintainer: Leonid Nasedkin <leonidnasedkin@gmail.com>
Installed-Size: $SIZE
Depends: $DEPENDS, hicolor-icon-theme
Recommends: gnome-shell-extension-appindicator
Section: web
Priority: optional
Homepage: https://github.com/EvilX/urlrouter
Description: Opens each link in the browser your rules choose
 URL Router takes the place of the system browser and passes each link on to
 the browser that your rules choose, by site, section of a site or regular
 expression. An icon in the top bar starts any of the browsers.
END

DEB=$OUT/${NAME}_${DEB_VERSION}_${ARCH}.deb
dpkg-deb --build --root-owner-group "$ROOT" "$DEB" > /dev/null
dpkg-deb --info "$DEB" | sed -n '/Package:/,$p'
echo "$DEB"
