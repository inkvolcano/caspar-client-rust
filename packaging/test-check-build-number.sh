#!/usr/bin/env bash
# Tests packaging/check-build-number.sh against a fake `gh` (no network).
#   packaging/test-check-build-number.sh
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
check="$here/check-build-number.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/shell.rs" <<'EOF'
    pub const DEV_BUILD_ID: &str = "322";
    pub const LAST_CPP_BUILD: u32 = 321;
EOF

# Fake gh: `gh api --paginate repos/<owner>/<repo>/releases?... --jq ...`
# prints $work/releases/<owner>_<repo> (one tag per line); no file = 404.
cat > "$work/gh" <<EOF
#!/usr/bin/env bash
path="\$3"; repo="\${path#repos/}"; repo="\${repo%/releases*}"
f="$work/releases/\${repo//\//_}"
[ -f "\$f" ] || { echo "HTTP 404" >&2; exit 1; }
cat "\$f"
EOF
chmod +x "$work/gh"
mkdir "$work/releases"

export GH="$work/gh" SHELL_RS="$work/shell.rs"
export RELEASE_REPO=inkvolcano/casparcg-builds GITHUB_REPOSITORY=inkvolcano/caspar-client-rust
builds="$work/releases/inkvolcano_casparcg-builds"
own="$work/releases/inkvolcano_caspar-client-rust"

failed=0
expect() { # expect pass|fail <description> <args...>
    local want="$1" what="$2" out got
    shift 2
    if out="$("$check" "$@" 2>&1)"; then got=pass; else got=fail; fi
    if [ "$got" = "$want" ]; then
        echo "ok   $what"
    else
        echo "FAIL $what: wanted $want, got $got"; echo "$out" | sed 's/^/     /'
        failed=1
    fi
}

printf 'v2.3.1-321\nv2.3.1-320\nv2.3.0-200\nnightly\n' > "$builds"
expect pass "322 above C++ 321" 2.3.1-322 strict
expect fail "321 is the last C++ build" 2.3.1-321 strict
expect fail "below the last C++ build" 2.3.1-100 strict
expect fail "no build number" 2.3.1 strict
expect pass "a dispatch only warns" 2.3.1-321

printf 'v2.3.1-325\n' >> "$builds"
expect fail "at or below the latest in casparcg-builds" 2.3.1-325 strict
expect fail "below the latest in casparcg-builds" 2.3.1-323 strict
expect pass "above it" 2.3.1-326 strict
printf 'v2.4.0-326\n' >> "$builds"
expect fail "a higher version with a lower build is still above" 2.3.1-327 strict
expect fail "a higher build number in a lower version is not passed" 2.4.0-326 strict
expect pass "both above" 2.4.0-327 strict

printf 'v2.4.0-330\n' > "$own"
expect fail "this repository's releases count too" 2.4.0-327 strict
printf 'v2.4.0-327\n' > "$own"
expect pass "a re-run finds its own tag here" 2.4.0-327 strict
printf 'v2.4.0-327\n' >> "$builds"
expect fail "but not in casparcg-builds, where it is already published" 2.4.0-327 strict
rm "$own"
expect pass "this repository unreadable only warns" 2.4.0-328 strict

rm "$builds"
expect fail "casparcg-builds unreadable fails a tag" 2.4.0-328 strict
expect pass "and only warns on a dispatch" 2.4.0-328

exit "$failed"
