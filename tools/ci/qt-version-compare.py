#!/usr/bin/env python3
"""Compare golden files regenerated under two Qt versions.

    tools/ci/qt-version-compare.py manifest  OUT_DIR
    tools/ci/qt-version-compare.py compare   BASE_DIR NEW_DIR [--summary FILE]

`manifest` runs in a work tree after the oracles have run. It records every
file under crates/ and oracle/ that git sees as modified, added or deleted
(the regenerated golden files), with its sha256, in OUT_DIR/manifest.json,
and writes OUT_DIR/golden.diff (git diff --binary, untracked files included).

`compare` reads two such directories: BASE from the job on the Qt the golden
files were made with (distro Qt 6.4.2), NEW from the job on the Qt under test
(6.5.3, as the released C++ client ships). A file whose content differs between
the two runs is a behaviour difference between the Qt versions, and the Rust
port, which matches the committed (6.4.2) files, may differ from the shipped
client there. Files that moved in both runs the same way are drift in the
original or the environment, not Qt, and are only listed. QT_VERSION files are
expected to differ and are ignored. Exits 1 when there is any Qt difference.
"""

import hashlib
import json
import os
import subprocess
import sys

ROOTS = ("crates", "oracle")
IGNORED_NAMES = {"QT_VERSION"}
DELETED = "deleted"


def git(*args):
    return subprocess.run(("git",) + args, check=True, capture_output=True).stdout


def manifest(out_dir):
    os.makedirs(out_dir, exist_ok=True)
    # -z keeps paths with odd characters intact; -uall lists untracked files
    # one by one instead of their directory.
    raw = git("status", "--porcelain", "-z", "-uall", "--", *ROOTS)
    entries = {}
    items = raw.split(b"\0")
    i = 0
    while i < len(items):
        item = items[i].decode()
        i += 1
        if not item:
            continue
        code, path = item[:2], item[3:]
        if code[0] in "RC":  # rename/copy: the source path follows
            i += 1
        if os.path.isfile(path):
            with open(path, "rb") as f:
                entries[path] = hashlib.sha256(f.read()).hexdigest()
        else:
            entries[path] = DELETED
    with open(os.path.join(out_dir, "manifest.json"), "w") as f:
        json.dump(entries, f, indent=1, sort_keys=True)
    # Include untracked files in the diff without staging anything for real.
    untracked = [p for p, h in entries.items() if h != DELETED]
    subprocess.run(["git", "add", "--intent-to-add", "--", *untracked], check=False,
                   capture_output=True)
    diff = git("diff", "--binary", "--", *ROOTS)
    with open(os.path.join(out_dir, "golden.diff"), "wb") as f:
        f.write(diff)
    print(f"{len(entries)} files differ from the committed ones")


def load(path):
    with open(os.path.join(path, "manifest.json")) as f:
        return json.load(f)


def file_diffs(diff_path):
    """Split a git diff into {path: text} (binary patches left as a note)."""
    out = {}
    try:
        with open(diff_path, "rb") as f:
            data = f.read().decode("utf-8", "replace")
    except FileNotFoundError:
        return out
    current, lines = None, []
    for line in data.splitlines(keepends=True):
        if line.startswith("diff --git "):
            if current:
                out[current] = "".join(lines)
            # "diff --git a/X b/X"
            current = line.rstrip("\n").split(" b/", 1)[-1]
            lines = [line]
        elif current:
            lines.append(line)
    if current:
        out[current] = "".join(lines)
    return out


def compare(base_dir, new_dir, summary):
    base, new = load(base_dir), load(new_dir)
    paths = sorted(set(base) | set(new))
    qt, drift = [], []
    for p in paths:
        if os.path.basename(p) in IGNORED_NAMES:
            continue
        b, n = base.get(p, "committed"), new.get(p, "committed")
        (qt if b != n else drift).append(p)

    diffs = file_diffs(os.path.join(new_dir, "golden.diff"))
    base_diffs = file_diffs(os.path.join(base_dir, "golden.diff"))
    out = ["# Oracle golden files: Qt 6.5.3 against Qt 6.4.2", ""]
    if qt:
        out.append(f"**{len(qt)} golden file(s) differ between the two Qt versions.** "
                   "The Rust port matches the 6.4.2 files, so the shipped (6.5.3) client "
                   "behaves differently there. Read each diff: port the 6.5.3 behaviour, "
                   "or record why not in the crate's DIFFERENCES.md.")
        out.append("")
        for p in qt:
            out.append(f"- `{p}` (6.4.2: {base.get(p, 'committed')[:12]}, "
                       f"6.5.3: {new.get(p, 'committed')[:12]})")
        out.append("")
        for p in qt:
            text = diffs.get(p) or base_diffs.get(p)
            if not text:
                continue
            side = "6.5.3 against the committed file" if p in diffs else \
                "6.4.2 against the committed file (6.5.3 matched the committed file)"
            if len(text) > 20000:
                text = text[:20000] + "\n... (cut; the full diff is in the artifact)\n"
            out += [f"<details><summary><code>{p}</code>: {side}</summary>", "",
                    "```diff", text.rstrip("\n"), "```", "", "</details>", ""]
    else:
        out.append("No golden file differs between Qt 6.4.2 and Qt 6.5.3.")
        out.append("")
    if drift:
        out.append(f"{len(drift)} file(s) moved the same way under both versions "
                   "(a change in the original or the environment, not Qt):")
        out.append("")
        out += [f"- `{p}`" for p in drift]
        out.append("")
    report = "\n".join(out)
    print(report)
    if summary:
        with open(summary, "a") as f:
            f.write(report + "\n")
    return 1 if qt else 0


def main(argv):
    if len(argv) >= 2 and argv[0] == "manifest":
        manifest(argv[1])
        return 0
    if len(argv) >= 3 and argv[0] == "compare":
        summary = None
        if "--summary" in argv:
            summary = argv[argv.index("--summary") + 1]
        return compare(argv[1], argv[2], summary)
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
