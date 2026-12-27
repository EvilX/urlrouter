#!/usr/bin/env bash
# Package repositories for dnf (Fedora) and apt (Ubuntu) as static files for
# GitHub Pages.
#   ./packaging/build-repo.sh <folder with new .rpm and .deb> <site folder>
# New packages join those already on the site (the gh-pages branch); the last
# KEEP versions stay for each system release and architecture. New RPMs and the
# metadata are signed with GPG_KEY_ID, already imported into gpg, no passphrase.
# Needs: createrepo_c (createrepo-c in Ubuntu), apt-ftparchive (apt-utils),
# rpmsign (rpm), gpg.
#
# Site layout:
#   rpm/fedora/<release>/<arch>/*.rpm + repodata/    release from .fc45 in the name
#   deb/pool/<codename>/*.deb, deb/dists/<codename>/  release from ~ubuntu24.04
#   urlrouter.repo, key.asc, key.gpg, index.html, icon.svg
set -euo pipefail

IN=$(realpath "$1")
SITE=$(realpath "$2")
KEEP=${KEEP:-3}
URL=${REPO_URL:-https://evilx.github.io/urlrouter}
NAME=urlrouter
: "${GPG_KEY_ID:?set it to the key that signs the repositories}"

GPG=(gpg --batch --yes --local-user "$GPG_KEY_ID")

# Ubuntu codenames, for the `deb … <codename> main` line on the user's side.
codename() {
    case "$1" in
        24.04) echo noble ;;
        26.04) echo resolute ;;
        *) echo "Unknown Ubuntu release $1: add its codename to build-repo.sh" >&2; exit 1 ;;
    esac
}

# Keeps the newest KEEP files, one file per version.
prune() {
    local dir=$1 pattern=$2
    find "$dir" -maxdepth 1 -name "$pattern" -printf '%f\n' | sort -V | head -n -"$KEEP" \
        | while read -r f; do rm -v "$dir/$f"; done
}

# --- RPM ---
shopt -s nullglob
for rpm in "$IN"/*.rpm; do
    f=$(basename "$rpm")
    [[ $f == *.src.rpm ]] && continue
    # urlrouter-1.0.0-1.fc45.x86_64.rpm
    [[ $f =~ \.fc([0-9]+)\.([a-z0-9_]+)\.rpm$ ]] || { echo "Cannot parse the name $f" >&2; exit 1; }
    dir=$SITE/rpm/fedora/${BASH_REMATCH[1]}/${BASH_REMATCH[2]}
    mkdir -p "$dir"
    cp "$rpm" "$dir/"
    # Signs the package itself (gpgcheck); older ones are signed already.
    # The gpg path is explicit: rpm in Ubuntu looks in the wrong place.
    rpmsign --addsign --define "_gpg_name $GPG_KEY_ID" --define "__gpg $(command -v gpg)" \
        "$dir/$f" > /dev/null 2>&1
done
for dir in "$SITE"/rpm/fedora/*/*/; do
    prune "$dir" "*.rpm"
    createrepo_c --quiet --update --no-database "$dir"
    # Signs the metadata (repo_gpgcheck), or a forged version list would pass.
    "${GPG[@]}" --armor --detach-sign --output "$dir/repodata/repomd.xml.asc" "$dir/repodata/repomd.xml"
done

# --- DEB ---
for deb in "$IN"/*.deb; do
    f=$(basename "$deb")
    # urlrouter_1.0.0-1~ubuntu24.04_amd64.deb
    [[ $f =~ ~ubuntu([0-9]+\.[0-9]+)_ ]] || { echo "Cannot parse the name $f" >&2; exit 1; }
    dir=$SITE/deb/pool/$(codename "${BASH_REMATCH[1]}")
    mkdir -p "$dir"
    cp "$deb" "$dir/"
done
if [ -d "$SITE/deb/pool" ]; then
    cd "$SITE/deb"
    for pool in pool/*/; do
        suite=$(basename "$pool")
        archs=$(find "$pool" -name '*.deb' -printf '%f\n' | sed 's/.*_\(.*\)\.deb$/\1/' | sort -u)
        for arch in $archs; do
            prune "$pool" "*_$arch.deb"
        done
        archs=$(find "$pool" -name '*.deb' -printf '%f\n' | sed 's/.*_\(.*\)\.deb$/\1/' | sort -u)
        rm -rf "dists/$suite"
        for arch in $archs; do
            out=dists/$suite/main/binary-$arch
            mkdir -p "$out"
            # Paths in Packages start at the repository root (deb/), as apt expects.
            apt-ftparchive --arch "$arch" packages "$pool" > "$out/Packages"
            gzip -9kn "$out/Packages"
        done
        apt-ftparchive \
            -o APT::FTPArchive::Release::Origin="$NAME" \
            -o APT::FTPArchive::Release::Label="$NAME" \
            -o APT::FTPArchive::Release::Suite="$suite" \
            -o APT::FTPArchive::Release::Codename="$suite" \
            -o APT::FTPArchive::Release::Components=main \
            -o APT::FTPArchive::Release::Architectures="${archs//$'\n'/ }" \
            release "dists/$suite" > "dists/$suite/Release"
        "${GPG[@]}" --clearsign --output "dists/$suite/InRelease" "dists/$suite/Release"
        "${GPG[@]}" --armor --detach-sign --output "dists/$suite/Release.gpg" "dists/$suite/Release"
    done
    cd - > /dev/null
fi

# --- Key, dnf repository file, page ---
gpg --batch --yes --armor --export "$GPG_KEY_ID" > "$SITE/key.asc"
gpg --batch --yes --export "$GPG_KEY_ID" > "$SITE/key.gpg"
cat > "$SITE/$NAME.repo" <<EOF
[$NAME]
name=URL Router
baseurl=$URL/rpm/fedora/\$releasever/\$basearch/
enabled=1
repo_gpgcheck=1
gpgcheck=1
gpgkey=$URL/key.asc
EOF
# Without .nojekyll GitHub Pages skips names that start with "_".
touch "$SITE/.nojekyll"
SRC=$(dirname "$(realpath "$0")")/..
sed "s|@URL@|$URL|g" "$SRC/packaging/site/index.html" > "$SITE/index.html"
cp "$SRC/data/dev.urlrouter.UrlRouter.svg" "$SITE/icon.svg"
find "$SITE" -name '*.rpm' -o -name '*.deb' | sed "s|$SITE/||" | sort
