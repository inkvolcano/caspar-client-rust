#!/usr/bin/env bash
# Tests packaging/release-body.sh against a fake `gh` and a fake
# release-notes (no network, no cargo).
#   packaging/test-release-body.sh
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
body="$here/release-body.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/shell.rs" <<'EOF2'
    pub const DEV_BUILD_ID: &str = "324";
    pub const LAST_CPP_BUILD: u32 = 321;
EOF2

cat > "$work/gh" <<EOF2
#!/usr/bin/env bash
[ -f "$work/releases" ] || { echo "HTTP 404" >&2; exit 1; }
cat "$work/releases"
EOF2
# Fake release-notes: says which build it was asked about; nothing for 999.
cat > "$work/notes" <<'EOF2'
#!/usr/bin/env bash
[ "$2" = 999 ] || printf '### The Rust Client\n\n- since %s\n' "$2"
EOF2
chmod +x "$work/gh" "$work/notes"

export GH="$work/gh" SHELL_RS="$work/shell.rs" RELEASE_NOTES="$work/notes"
export RELEASE_REPO=inkvolcano/casparcg-builds

failed=0
expect() { # expect <description> <text that must be in the body> <version>
    local what="$1" want="$2" out
    out="$("$body" "$3" 2>/dev/null)"
    if [[ "$out" == *"$want"* ]]; then
        echo "ok   $what"
    else
        echo "FAIL $what: no '$want' in"; echo "$out" | sed 's/^/     /'
        failed=1
    fi
}

expect "unreadable repository: since the last C++ build" "- since 321" 2.3.1-322
printf 'v2.3.1-321\nv2.3.1-320\nnightly\n' > "$work/releases"
expect "first Rust build: since 321" "Since build 321." 2.3.1-322
expect "the updater's heading" "## What's new" 2.3.1-322
expect "install text follows" "## Installing" 2.3.1-322
expect "install text itself" "Check for Updates" 2.3.1-322
printf 'v2.3.1-323\nv2.3.1-322\nv2.3.1-321\n' > "$work/releases"
expect "since the newest build below" "- since 323" 2.3.1-324
printf 'v2.3.1-325\nv2.3.1-321\n' > "$work/releases"
expect "builds above are ignored" "- since 321" 2.3.1-324

out="$(RELEASE_NOTES="$work/notes" SHELL_RS="$work/shell.rs" GH=/bin/false \
       bash -c "sed 's/LAST_CPP_BUILD: u32 = 321/LAST_CPP_BUILD: u32 = 999/' '$work/shell.rs' > '$work/s2'; SHELL_RS='$work/s2' '$body' 2.3.1-1000" 2>/dev/null)"
if [[ "$out" != *"What's new"* && "$out" == "## Installing"* ]]; then
    echo "ok   nothing new: no What's new section"
else
    echo "FAIL nothing new: got"; echo "$out" | sed 's/^/     /'; failed=1
fi

if "$body" 2.3.1 >/dev/null 2>&1; then echo "FAIL no build number accepted"; failed=1; else echo "ok   no build number refused"; fi

exit "$failed"
