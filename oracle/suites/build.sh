#!/usr/bin/env bash
# Build and run the original client's own test suites; see README.md here.
#
#   oracle/suites/build.sh /path/to/casparcg-client [run.py options]
set -euo pipefail
exec python3 -I "$(cd "$(dirname "$0")" && pwd)/run.py" "$@"
