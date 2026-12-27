#!/usr/bin/env bash
# The project page: index.html, sitemap.xml, icon and screenshots.
#   ./packaging/build-site.sh <site folder>
# build-repo.sh runs it on every release; run it alone to update only the page.
set -euo pipefail
URL=${REPO_URL:-https://evilx.github.io/urlrouter}
SITE=$(realpath -m "$1")
SRC=$(dirname "$(realpath "$0")")/..

mkdir -p "$SITE/screenshots"
sed "s|@URL@|$URL|g" "$SRC/packaging/site/index.html" > "$SITE/index.html"
# The page in three languages (?lang=). No robots.txt: search engines read it
# only at the root of the domain, which belongs to the evilx.github.io project.
sed -e "s|@URL@|$URL|g" -e "s|@DATE@|$(date -u +%F)|g" "$SRC/packaging/site/sitemap.xml" > "$SITE/sitemap.xml"
cp "$SRC/data/dev.urlrouter.UrlRouter.svg" "$SITE/icon.svg"
cp "$SRC"/docs/screenshots/{rules,rule}-{en,ru}.png "$SITE/screenshots/"
