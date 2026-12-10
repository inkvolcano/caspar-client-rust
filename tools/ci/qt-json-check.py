#!/usr/bin/env python3
"""Keeps `caspar_common::qt_json` the one Qt JSON implementation (item 314).

    python3 -I tools/ci/qt-json-check.py

The C++ client reads and writes all of its JSON with QJsonDocument, whose
parser and writer differ from serde_json's in ways a person can see or a
server can tell apart: unknown escapes (`"C:\\CasparCG"`), byte order marks,
raw control characters, key order, number formatting (`1e+20`, `1e-04`). The
port of that is `crates/caspar-common/src/qt_json.rs`. This check fails on:

- a file named `qjson.rs` anywhere under crates/ (a crate's own Qt JSON
  copy, as caspar-sheets, caspar-push and caspar-settings once had);
- `serde_json` in the source (src/, not tests/ or benches/) of a crate whose
  JSON is Qt's, unless the file is listed in ALLOWED below with its reason.

A test may still use serde_json, for example to read a reply from a server
that is neither client. Exits 1 and says why when a rule is broken.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CRATES = os.path.join(ROOT, "crates")

# Crates whose JSON never meets Qt: the CI performance tooling writes and
# reads its own history files. Every other crate is checked.
NOT_QT = {
    "caspar-perf-gates": "CI tooling: its own results and history files, never read by Qt",
}

# serde_json in a checked crate's source, each with why it is there. Shrink
# this list; do not grow it without a reason a reviewer can check.
ALLOWED = {
    "crates/caspar-osc/src/json.rs": "only the doc comment names serde_json; the parser is a QJsonDocument port of its own that keeps lone surrogates as UTF-16, which qt_json reads as U+FFFD",
    "crates/caspar-common/src/layout_preset.rs": "reads layout preset JSON; to move onto qt_json",
    "crates/caspar-common/src/server_releases.rs": "reads GitHub's release list; to move onto qt_json",
    "crates/caspar-preview/src/media/ffmpeg.rs": "reads ffprobe's JSON, which the C++ client never parses",
    "crates/caspar-updater/src/client_update.rs": "reads GitHub's replies; to move onto qt_json",
    "crates/caspar-updater/src/json.rs": "QJsonValue accessors over GitHub's replies; to move onto qt_json",
    "crates/caspar-updater/src/repo_publisher.rs": "GitHub publishing bodies; to move onto qt_json",
}

SERDE = re.compile(r"\bserde_json\b")


def rel(path):
    return os.path.relpath(path, ROOT).replace(os.sep, "/")


def main():
    problems = []
    seen_allowed = set()
    for crate in sorted(os.listdir(CRATES)):
        crate_dir = os.path.join(CRATES, crate)
        if not os.path.isdir(crate_dir):
            continue
        for dirpath, dirnames, filenames in os.walk(crate_dir):
            dirnames[:] = [d for d in dirnames if d not in ("target", "build")]
            for name in filenames:
                path = os.path.join(dirpath, name)
                if name == "qjson.rs":
                    problems.append(
                        f"{rel(path)}: a crate-local Qt JSON file; use caspar_common::qt_json"
                    )
                if crate in NOT_QT or not name.endswith(".rs"):
                    continue
                parts = rel(path).split("/")
                if len(parts) < 3 or parts[2] != "src":
                    continue
                text = open(path, encoding="utf-8").read()
                if not SERDE.search(text):
                    continue
                key = rel(path)
                if key in ALLOWED:
                    seen_allowed.add(key)
                    continue
                line = next(
                    i for i, l in enumerate(text.splitlines(), 1) if SERDE.search(l)
                )
                problems.append(
                    f"{key}:{line}: serde_json in a crate whose JSON is Qt's; "
                    "use caspar_common::qt_json, or list the file in "
                    "tools/ci/qt-json-check.py with its reason"
                )
    for stale in sorted(set(ALLOWED) - seen_allowed):
        problems.append(
            f"{stale}: listed in tools/ci/qt-json-check.py but no longer uses serde_json; "
            "take it off the list"
        )
    if problems:
        for p in problems:
            print(f"::error::{p}")
        return 1
    print(
        f"qt_json is the only Qt JSON code; {len(ALLOWED)} serde_json uses listed with a reason"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
