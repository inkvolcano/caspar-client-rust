#!/usr/bin/env python3
"""Who reads each setting the Settings window writes, in the original and here.

    python3 tools/settings-readers.py <casparcg-client checkout> [--check]

Takes every Configuration key the original's Settings window writes, from
crates/caspar-ui/tests/golden/settings_window.golden, and lists where each is
read outside the Settings dialog: in the original's src/ (not
SettingsDialog.cpp) and in this repository's crates (not caspar-panel-settings,
not tests). A key the original reads somewhere and the port reads nowhere is a
setting that is saved but changes nothing: printed as a gap. Keys built from a
prefix ("PanelSizeMode_" + panel, "Hotkey" + action) are looked up by the
prefix as well.

Prints a Markdown table (docs/parity/settings-window.md includes it). With
--check, exits 1 when there is a gap not listed in WAIVED below.
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GOLDEN = os.path.join(ROOT, "crates/caspar-ui/tests/golden/settings_window.golden")

# Read by the dialog only, in both: nothing outside Settings uses them.
# key -> why the port having no reader is right.
WAIVED = {
    "ShowLegacyPanels": "read by the Settings window's own layout editor in both (LayoutEditorWidget / layout_editor.rs)",
    "ShowThumbnailTooltip": "the original reads it only for the rows' thumbnail label, which is hidden and never shown (setThumbnail returns early), so it changes nothing there either",
}

PREFIXES = ["PanelSizeMode_", "Hotkey", "HeaderLine_", "HeaderBlock_", "HeaderText_", "SimpleLayoutPanel"]


def keys_written():
    keys = set()
    for line in open(GOLDEN, encoding="utf-8"):
        if line.startswith("# OK alone writes: "):
            fields = line[len("# OK alone writes: "):].split(" ")
        elif line.startswith("#"):
            continue
        else:
            parts = line.rstrip("\n").split(" | ")
            if len(parts) < 8:
                continue
            fields = parts[7].split(" ")
        for f in fields:
            m = re.match(r"^([A-Za-z][A-Za-z0-9_]*)=", f)
            if m:
                keys.add(m.group(1))
    return sorted(keys)


def files(top, exts, skip):
    for base, dirs, names in os.walk(top):
        dirs[:] = [d for d in dirs if d not in ("target", ".git", "build", "build-oracle", "lib")]
        for n in names:
            path = os.path.join(base, n)
            if os.path.splitext(n)[1] in exts and not skip(path):
                yield path


def strip_rust_tests(text):
    # Drop `#[cfg(test)] mod tests { ... }` blocks: a test reading a key is not
    # the client reading it.
    out, i = [], 0
    for m in re.finditer(r"#\[cfg\(test\)\]\s*mod\s+\w+\s*\{", text):
        if m.start() < i:
            continue
        out.append(text[i:m.start()])
        depth, j = 1, m.end()
        while j < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[j], 0)
            j += 1
        i = j
    out.append(text[i:])
    return "".join(out)


def readers(paths, text_of, key):
    needles = ['"%s"' % key]
    for p in PREFIXES:
        if key.startswith(p) and key != p:
            # The prefix opening a string: "PanelSizeMode_" + id, or
            # format!("PanelSizeMode_{id}").
            needles.append('"%s' % p)
    found = []
    for path, text in paths:
        if any(n in text for n in needles):
            found.append(path)
    return found


def short(path, base):
    rel = os.path.relpath(path, base)
    parts = rel.split(os.sep)
    if parts[0] == "crates":
        return parts[1]
    if parts[0] == "src":
        return "/".join(parts[1:])
    return rel


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    check = "--check" in sys.argv
    client = os.path.abspath(args[0])
    cpp = [(p, open(p, encoding="utf-8", errors="replace").read())
           for p in files(os.path.join(client, "src"), {".cpp", ".h"},
                          lambda p: os.path.basename(p).startswith("SettingsDialog") or "/Tests/" in p)]
    rust = [(p, strip_rust_tests(open(p, encoding="utf-8").read()))
            for p in files(os.path.join(ROOT, "crates"), {".rs"},
                           lambda p: "/caspar-panel-settings/" in p or "/tests/" in p or "/benches/" in p or "/examples/" in p)]
    rows, gaps = [], []
    for key in keys_written():
        c = sorted({short(p, client) for p in readers(cpp, None, key)})
        r = sorted({short(p, ROOT) for p in readers(rust, None, key)})
        state = "read in both" if c and r else ("gap" if c else ("Rust only" if r else "neither"))
        if state == "gap" and key not in WAIVED:
            gaps.append(key)
        rows.append((key, ", ".join(c) or "-", ", ".join(r) or "-", state + (" (waived: %s)" % WAIVED[key] if key in WAIVED else "")))
    print("| Setting | Read in the original | Read in the port | |")
    print("|---|---|---|---|")
    for key, c, r, s in rows:
        print("| `%s` | %s | %s | %s |" % (key, c, r, s))
    print()
    print("%d settings; %d read in the original and nowhere in the port: %s" % (len(rows), len(gaps), ", ".join(gaps) or "none"))
    if check and gaps:
        sys.exit(1)


if __name__ == "__main__":
    main()
