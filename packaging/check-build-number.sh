#!/usr/bin/env bash
# Refuses a release whose build number is not above every build already
# published (docs/releasing.md, "One build count").
#
#   packaging/check-build-number.sh <version> [strict]
#
# <version> is the tag without its "v", e.g. 2.3.1-322. With "strict" (a tag
# that will publish) every problem is an error; without it (a dispatch, which
# publishes nothing) a problem is a warning and the script succeeds.
#
# Checked, in order:
#   1. the build is above LAST_CPP_BUILD in crates/caspar-ui/src/shell.rs, the
#      last C++ build: a venue on it reads an equal number as itself;
#   2. the build and the version are above every release in RELEASE_REPO
#      (where publish puts it: inkvolcano/casparcg-builds, which the C++ and
#      Rust updaters both read) - its latest build, whichever client made it;
#   3. the same for this repository's own releases, if it has any.
# A release repository that cannot be read fails a strict run: the check is the
# only thing between a reused number and a venue offered the wrong build.
#
# Environment: GH_TOKEN (read access to RELEASE_REPO), RELEASE_REPO,
# GITHUB_REPOSITORY. SHELL_RS overrides the shell.rs path; GH overrides `gh`
# (tests).
set -euo pipefail

version="${1:?usage: check-build-number.sh <version> [strict]}"
strict="${2:-}"
gh="${GH:-gh}"
shell_rs="${SHELL_RS:-crates/caspar-ui/src/shell.rs}"
release_repo="${RELEASE_REPO:?RELEASE_REPO is not set}"
own_repo="${GITHUB_REPOSITORY:-}"

fail() {
    if [ "$strict" = strict ]; then
        echo "::error::$1"
        exit 1
    fi
    echo "::warning::$1"
    exit 0
}

# v2.3.1-206, 2.3.1-build206, 2.3.1.206 -> "2.3.1.206"; anything else -> "".
key() {
    echo "$1" | sed -nE 's/^v?([0-9]+)\.([0-9]+)\.([0-9]+)[-.]?(build)?([0-9]+)$/\1.\2.\3.\5/p'
}
build_of() { echo "${1##*.}"; }

mine="$(key "$version")"
[ -n "$mine" ] || fail "v$version has no build number (expected v<major>.<minor>.<revision>-<build>)"
my_build="$(build_of "$mine")"

last_cpp="$(sed -nE 's/^ *pub const LAST_CPP_BUILD: u32 = ([0-9]+);/\1/p' "$shell_rs")"
[ -n "$last_cpp" ] || fail "LAST_CPP_BUILD not found in $shell_rs"
if [ "$my_build" -le "$last_cpp" ]; then
    fail "build $my_build is not above the last C++ build ($last_cpp). Raise DEV_BUILD_ID in $shell_rs."
fi

check_repo() {
    local repo="$1" required="$2" tags tag theirs highest
    if ! tags="$("$gh" api --paginate "repos/$repo/releases?per_page=100" --jq '.[].tag_name' 2>/dev/null)"; then
        if [ "$required" = required ]; then
            fail "cannot read the releases of $repo (does RELEASE_TOKEN have read access?); build numbers there are unchecked"
        fi
        echo "::warning::cannot read the releases of $repo; its build numbers are not checked"
        return 0
    fi
    for tag in $tags; do
        # A re-run of this tag in this repository: its own earlier release.
        [ "$tag" = "v$version" ] && [ "$repo" = "$own_repo" ] && [ "$repo" != "$release_repo" ] && continue
        theirs="$(key "$tag")"
        [ -n "$theirs" ] || continue
        highest="$(printf '%s\n%s\n' "$theirs" "$mine" | sort -V | tail -n1)"
        if [ "$highest" = "$theirs" ] || [ "$(build_of "$theirs")" -ge "$my_build" ]; then
            fail "$repo already has $tag (build $(build_of "$theirs")), at or above v$version (build $my_build). Raise DEV_BUILD_ID in $shell_rs above it."
        fi
    done
}

check_repo "$release_repo" required
if [ -n "$own_repo" ] && [ "$own_repo" != "$release_repo" ]; then
    check_repo "$own_repo" optional
fi
echo "v$version (build $my_build) is above the last C++ build ($last_cpp) and every build published in $release_repo${own_repo:+ and $own_repo}"
