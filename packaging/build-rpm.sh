#!/usr/bin/env bash
# Builds the RPM: sources from git, including uncommitted changes to tracked
# files, plus vendored Cargo dependencies. Result: target/rpmbuild/RPMS.
set -euo pipefail
cd "$(dirname "$0")/.."

NAME=urlrouter
SPEC=packaging/$NAME.spec
VERSION=$(rpmspec -q --srpm --qf '%{version}' "$SPEC")
TOP=$PWD/target/rpmbuild
mkdir -p "$TOP"/{SOURCES,SPECS}

REV=$(git stash create || true)
git archive --format=tar.gz --prefix="$NAME-$VERSION/" -o "$TOP/SOURCES/$NAME-$VERSION.tar.gz" "${REV:-HEAD}"

VENDOR_TMP=$(mktemp -d)
trap 'rm -rf "$VENDOR_TMP"' EXIT
cargo vendor --locked --versioned-dirs "$VENDOR_TMP/vendor" > /dev/null
tar -C "$VENDOR_TMP" -cJf "$TOP/SOURCES/$NAME-$VERSION-vendor.tar.xz" vendor

# rpm does not know a Rust installed with rustup; skip the check then.
NODEPS=()
if ! rpm -q cargo rust > /dev/null 2>&1 && command -v cargo > /dev/null; then
    echo "cargo and rust do not come from dnf (rustup?): rpmbuild --nodeps"
    NODEPS=(--nodeps)
fi
rpmbuild -bb "${NODEPS[@]}" --define "_topdir $TOP" "$SPEC"
find "$TOP/RPMS" -name "$NAME-$VERSION-*.rpm"
