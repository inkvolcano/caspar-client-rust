#!/usr/bin/env bash
# Writes THIRD-PARTY-NOTICES.txt, the notices every package ships (work item
# 123): the licence of every Rust crate built into caspar-client and
# caspar-push (CasparCG Template Push, shipped beside it), from
# `cargo about`, then the notices in packaging/notices/extra (fonts, NDI). The
# FFmpeg programs carry their own FFMPEG-NOTICE.txt, which this one points to.
#
#   packaging/notices/generate.sh <version> <out-file>
#
# Needs cargo-about (CARGO_ABOUT_VERSION below; CI installs that version).
# Fails if a crate's licence is not in about.toml's accepted list or its
# licence text can't be found, so a dependency that can't be shipped under the
# GPL v3 stops the release instead of going out without its notice.
set -euo pipefail

CARGO_ABOUT_VERSION=0.9.3

if [ $# -ne 2 ]; then
    echo "usage: $0 <version> <out-file>" >&2
    exit 2
fi
version="v${1#v}"
out=$2
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)

have=$(cargo about --version 2>/dev/null | awk '{print $2}') || true
if [ "$have" != "$CARGO_ABOUT_VERSION" ]; then
    echo "cargo-about $CARGO_ABOUT_VERSION is needed (found: ${have:-none})." >&2
    echo "  cargo install cargo-about --locked --features cli --version $CARGO_ABOUT_VERSION" >&2
    exit 1
fi

# about.toml and deny.toml (cargo deny, on every pull request) must accept the
# same licences, or one of them lets through what the other refuses.
# The quoted names in the first `<key> = [ ... ]` list after <section>.
licence_list() { # <file> <section-line> <key>
    awk -v section="$2" -v key="$3" '
        BEGIN { in_section = (section == "") }
        section != "" && $0 == section { in_section = 1; next }
        in_section && $0 ~ "^" key " *= *\\[" { in_list = 1; next }
        in_list && /^\]/ { exit }
        in_list {
            sub(/#.*/, "")
            while (match($0, /"[^"]*"/)) {
                print substr($0, RSTART + 1, RLENGTH - 2)
                $0 = substr($0, RSTART + RLENGTH)
            }
        }
    ' "$1" | sort
}
if [ -f "$root/deny.toml" ]; then
    about_list=$(licence_list "$root/about.toml" "" accepted)
    deny_list=$(licence_list "$root/deny.toml" "[licenses]" allow)
    if [ -z "$about_list" ] || [ "$about_list" != "$deny_list" ]; then
        echo "about.toml accepted and deny.toml [licenses] allow differ:" >&2
        diff <(echo "$about_list") <(echo "$deny_list") | sed 's/^</  only in about.toml:/; s/^>/  only in deny.toml: /' | grep only >&2 || true
        exit 1
    fi
fi

tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT

# Every feature, so the notices cover the release build (playback, web view,
# audio) whatever features a package turns on. The whole workspace, so the
# crates only Template Push uses (ureq, webpki-roots, plist, winreg) are in it
# too: the other members are libraries of these two, and dev and build
# dependencies are ignored (about.toml), so nothing unshipped is listed.
cargo about generate \
    --config "$root/about.toml" \
    --manifest-path "$root/Cargo.toml" --workspace \
    --all-features --locked --fail \
    --output-file "$tmp" \
    "$here/notices.hbs"

extra_summary=$(cat <<'TXT'
  Fonts        Open Sans, GNU FreeFont symbols and Noto Emoji, embedded in
               the executable: see "Fonts" at the end of this file.
  NDI          NDI® is a registered trademark of Vizrt NDI AB. The NDI
               runtime is under its own licence: see "NDI" at the end of
               this file.
TXT
)

mkdir -p "$(dirname "$out")"
{
    # Placeholders in notices.hbs; awk, not sed, as the summary spans lines.
    # The summary goes through the environment: macOS awk refuses a -v
    # value with a newline in it.
    EXTRA_SUMMARY="$extra_summary" awk -v version="$version" '
        { gsub(/@VERSION@/, version) }
        /^@EXTRA_SUMMARY@$/ { print ENVIRON["EXTRA_SUMMARY"]; next }
        { print }
    ' "$tmp"
    for f in "$here"/extra/*.txt; do
        echo
        cat "$f"
    done
} > "$out"

# HTML-escaped characters from the template engine would garble plain text.
if grep -q '&quot;\|&amp;\|&lt;\|&gt;\|&#x27;' "$out"; then
    echo "$out has HTML entities in it; notices.hbs must use {{{ }}} for text" >&2
    rm -f "$out"
    exit 1
fi

echo "Wrote $out ($(grep -c '' "$out") lines)"
