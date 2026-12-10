#!/usr/bin/env bash
# Unmounts a dmg mounted by a CI step. Right after the app on it has run, or
# while Spotlight or XProtect still reads it, `hdiutil detach` fails with
# "Resource busy" (exit 16): a flake seen in release-unix's smoke test
# (docs/testing/flakes.md). Try a few times, then force it.
set -euo pipefail
mount="$1"
for attempt in 1 2 3 4 5; do
  if hdiutil detach "$mount"; then
    exit 0
  fi
  echo "detach $mount: busy (attempt $attempt), retrying"
  sleep 3
done
hdiutil detach -force "$mount"
