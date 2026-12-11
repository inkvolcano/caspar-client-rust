#!/usr/bin/env python3
"""Side-by-side sheets of drive.py's pictures (item 390).

    tests/visual/desktops/compare.py <out-dir>

<out-dir> holds <desktop>-cpp/ and <desktop>-rust/ from drive.py. Writes
<out-dir>/compare/<desktop>-<scene>.png (C++ left, Rust right, half size)
and <out-dir>/summary.md: per desktop and scene what the desktop knows the
window by (Wayland app_id or X11 WM_CLASS) and what the clipboard offered
after Ctrl+C.
"""

import json
import os
import subprocess
import sys


def load(path):
    try:
        with open(path) as f:
            return {s["scene"]: s for s in json.load(f)}
    except (OSError, ValueError):
        return {}


def identity(scene):
    if not scene:
        return "-"
    if scene.get("wayland"):
        return "Wayland app_id `%s`" % scene.get("app_id")
    for line in scene.get("x11", []):
        if line.startswith("WM_CLASS"):
            return "X11 " + line.split("=", 1)[1].strip()
    return "?"


def clipboard(scene):
    clip = (scene or {}).get("clipboard")
    if not clip:
        return "-"
    return "%d chars; %s" % (clip["text_length"], ", ".join(clip["types"]) or "nothing offered")


def main():
    out = sys.argv[1]
    sheets = os.path.join(out, "compare")
    os.makedirs(sheets, exist_ok=True)
    lines = ["# Linux desktops: C++ vs Rust", ""]
    for desktop in ("gnome", "kde"):
        cpp, rust = load(os.path.join(out, desktop + "-cpp", "scenes.json")), load(
            os.path.join(out, desktop + "-rust", "scenes.json"))
        if not cpp and not rust:
            continue
        lines += ["## " + desktop, "", "| scene | C++ | Rust | sheet |", "|---|---|---|---|"]
        for name in list(dict.fromkeys(list(cpp) + list(rust))):
            pictures = [os.path.join(out, "%s-%s" % (desktop, kind), name + ".png") for kind in ("cpp", "rust")]
            sheet = os.path.join(sheets, "%s-%s.png" % (desktop, name))
            if all(os.path.exists(p) for p in pictures):
                subprocess.run(["convert", "(", pictures[0], "-resize", "50%", ")", "(", pictures[1], "-resize",
                                "50%", ")", "+append", sheet], check=True)
            c, r = cpp.get(name), rust.get(name)

            def cell(s):
                if not s:
                    return "-"
                if "error" in s:
                    return "error: " + s["error"]
                parts = [identity(s)]
                if "clipboard" in s:
                    parts.append("clipboard: " + clipboard(s))
                return "<br>".join(parts)

            lines.append("| %s | %s | %s | %s |" % (name, cell(c), cell(r),
                                                    os.path.basename(sheet) if os.path.exists(sheet) else "-"))
        lines.append("")
    with open(os.path.join(out, "summary.md"), "w") as f:
        f.write("\n".join(lines))
    print("\n".join(lines))


if __name__ == "__main__":
    main()
