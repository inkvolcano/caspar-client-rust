#!/bin/sh
# Stops what start.sh started in <work-dir>.
work="$1"
for name in server scanner xvfb; do
  if [ -f "$work/$name.pid" ]; then
    kill "$(cat "$work/$name.pid")" 2>/dev/null || true
    rm -f "$work/$name.pid"
  fi
done
