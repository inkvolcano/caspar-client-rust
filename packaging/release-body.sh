#!/usr/bin/env bash
# Writes a release's notes: what is new since the build venues have now, then
# how to install (packaging/release-notes.md).
#
#   packaging/release-body.sh <version> > body.md
#
# <version> is the tag without its "v", e.g. 2.3.1-322. "What's new" is what
# docs/user/CHANGES.md gained since the newest build below this one in
# RELEASE_REPO, from the release-notes tool (crates/caspar-docs, the port of
# tools/release-notes.py). It sits under "## What's new", the heading Check for
# Updates looks for (caspar_common::client_release::whats_new): the update
# window shows that part of every build between the running one and the one
# chosen. Nothing new in the changelog leaves the section out.
#
# When RELEASE_REPO cannot be read, or has no build below this one, the notes
# run from LAST_CPP_BUILD in shell.rs, the C++ client's last build.
#
# Environment: RELEASE_REPO, GH_TOKEN (read access to it). RELEASE_NOTES
# overrides the release-notes command; GH overrides `gh`; SHELL_RS the
# shell.rs path (tests).
set -euo pipefail

version="${1:?usage: release-body.sh <version>}"
gh="${GH:-gh}"
shell_rs="${SHELL_RS:-crates/caspar-ui/src/shell.rs}"
release_repo="${RELEASE_REPO:?RELEASE_REPO is not set}"
here="$(cd "$(dirname "$0")" && pwd)"
read -r -a release_notes <<< "${RELEASE_NOTES:-cargo run -q -p caspar-docs --bin release-notes --}"

build_of_tag() {
    echo "$1" | sed -nE 's/^v?[0-9]+\.[0-9]+\.[0-9]+[-.]?(build)?([0-9]+)$/\2/p'
}

mine="$(build_of_tag "$version")"
[ -n "$mine" ] || { echo "release-body.sh: $version has no build number" >&2; exit 1; }

since="$(sed -nE 's/^ *pub const LAST_CPP_BUILD: u32 = ([0-9]+);/\1/p' "$shell_rs")"
[ -n "$since" ] || { echo "release-body.sh: LAST_CPP_BUILD not found in $shell_rs" >&2; exit 1; }

if tags="$("$gh" api --paginate "repos/$release_repo/releases?per_page=100" --jq '.[].tag_name' 2>/dev/null)"; then
    for tag in $tags; do
        b="$(build_of_tag "$tag")"
        [ -n "$b" ] || continue
        if [ "$b" -lt "$mine" ] && [ "$b" -gt "$since" ]; then
            since="$b"
        fi
    done
else
    echo "release-body.sh: cannot read the releases of $release_repo; what's new is since build $since" >&2
fi

notes="$("${release_notes[@]}" --since-build "$since")"

if [ -n "$notes" ]; then
    printf '## What'"'"'s new\n\nSince build %s.\n\n%s\n\n' "$since" "$notes"
fi
printf '## Installing\n\n'
cat "$here/release-notes.md"
