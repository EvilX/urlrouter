#!/usr/bin/env bash
# Installs URL Router for the current user; --uninstall removes it.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

id=dev.urlrouter.UrlRouter
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/urlrouter"
desktop="$data/applications/$id.desktop"
icon="$data/icons/hicolor/scalable/apps/$id.svg"

refresh() {
    update-desktop-database "$data/applications" 2>/dev/null || true
    gtk4-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
}

case "${1:-}" in
"") ;;
--uninstall)
    for scheme in http https; do
        if [[ "$(xdg-mime query default "x-scheme-handler/$scheme")" == "$id.desktop" ]]; then
            echo "URL Router is still your system browser." >&2
            echo "Open it and choose “Restore Previous System Browser” in the menu, or pick" >&2
            echo "another browser in the system settings, then run this again." >&2
            exit 1
        fi
    done
    rm -f "$bin" "$desktop" "$icon"
    refresh
    echo "Removed. Your settings are kept in ${XDG_CONFIG_HOME:-$HOME/.config}/urlrouter."
    exit
    ;;
*)
    echo "Usage: $0 [--uninstall]" >&2
    exit 2
    ;;
esac

cargo build --release --locked
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/urlrouter" "$bin"
install -Dm644 "data/$id.svg" "$icon"
# An absolute path works even when ~/.local/bin is not in the session's PATH.
# Quoted only when it must be: xdg-open cannot read a quoted one.
command="$bin"
[[ "$bin" == *[[:space:]]* ]] && command="\"$bin\""
mkdir -p "$(dirname "$desktop")"
while IFS= read -r line; do
    [[ "$line" == Exec=* ]] && line="Exec=$command %U"
    printf '%s\n' "$line"
done < "data/$id.desktop" > "$desktop"
refresh
echo "Installed. Open “URL Router” from the applications menu and press “Set as System Browser”."
