#!/usr/bin/env bash
# Prints how each patched crate in third_party/ differs from its crates.io
# release (see third_party/README.md). Downloads each release to a temp dir.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for dir in third_party/*/; do
  name=$(basename "$dir")
  version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$dir/Cargo.toml" | head -n1)
  curl -sSfL "https://static.crates.io/crates/$name/$name-$version.crate" | tar -xz -C "$tmp"
  echo "== $name $version"
  diff -ru "$tmp/$name-$version/src" "$dir/src" || true
done
