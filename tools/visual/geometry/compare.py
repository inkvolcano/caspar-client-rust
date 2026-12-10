#!/usr/bin/env python3
"""Match the C++ and Rust widget dumps of run.py and report every rectangle
that is off by more than a pixel (item 407).

    compare.py OUT_DIR [--tolerance 1] [--report OUT_DIR/report.md]

Widgets are matched by their text: a C++ QLabel/QAbstractButton/tab/menu
entry/header section/tree row and a Rust AccessKit node with the same text
(Qt's & mnemonics and surrounding blanks dropped). When one text is on several
widgets, the nearest pairs are taken first. Widgets without text, and texts
only one client shows, are listed apart: they are what the Rust window does
not expose (custom-painted) or what one client lacks.

Writes report.md and report.json (per scene: matched, off, cpp_only,
rust_only) and prints one summary line per scene.
"""
import argparse
import json
import os
import re
import sys

# C++ classes whose text is a widget the Rust window has too; containers
# repeat their children's text (a QTabWidget has none, but a QGroupBox's
# title is drawn by the box).
SKIP_CLASSES = {"QWidget", "QFrame", "QStackedWidget", "QScrollArea", "QSplitter", "QTabWidget",
                "QSplitterHandle", "QStatusBar", "QMainWindow", "QDockWidget"}
# The Rust roles that are not a widget of their own.
SKIP_ROLES = {"Window", "GenericContainer", "Pane", "ScrollView", "Group", "Splitter"}


# Rust accessible names for what the C++ shows as a glyph: the same widget.
ALIASES = {"Menu": "≡", "Find previous": "▲", "Find next": "▼"}


def norm(text, kind="cpp"):
    text = text.replace("&&", "\0").replace("&", "").replace("\0", "&")
    text = text.replace("…", "...")
    text = re.sub(r"\s+", " ", text).strip()
    # A placeholder's "..." is not always kept by the port's accessible name
    # ("Find in all rundowns..." is read out without it); buttons keep it.
    if kind == "cpp" and text.endswith("...") and not text.startswith("Choose"):
        text = text[:-3].rstrip()
    if kind == "rust":
        text = ALIASES.get(text, text).removesuffix("...").rstrip() if not text.startswith("Choose") else text
    return text


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def entries(doc, kind):
    out = []
    for w in doc["widgets"]:
        text = norm(w.get("text", ""), kind)
        if not text:
            continue
        if kind == "cpp" and w["class"] in SKIP_CLASSES:
            continue
        if kind == "rust" and w["role"] in SKIP_ROLES:
            continue
        # A QLabel is compared by where its text is: an egui label's
        # rectangle is its text, not the cell the layout gave it.
        x, y, wd, ht = w.get("text_rect") or w["rect"]
        if wd <= 0 or ht <= 0:
            continue
        what = w["class"] + (" " + w["name"] if w.get("name") else "") if kind == "cpp" else w["role"]
        out.append({"text": text, "what": what, "rect": [round(v, 1) for v in (x, y, wd, ht)]})
    # The same widget can be listed twice on the Rust side (a button and its
    # label node): keep one per text and rect.
    seen, unique = set(), []
    for e in out:
        key = (e["text"], tuple(round(v) for v in e["rect"]))
        if key not in seen:
            seen.add(key)
            unique.append(e)
    return unique


def centre(r):
    return (r[0] + r[2] / 2, r[1] + r[3] / 2)


# Two widgets with the same text further apart than this (centre to centre)
# are different widgets, not one widget misplaced.
MAX_DISTANCE = float(os.environ.get("MAX_DISTANCE", "120"))


def match(cpp, rust):
    by_text = {}
    for i, e in enumerate(cpp):
        by_text.setdefault(e["text"], ([], []))[0].append(i)
    for j, e in enumerate(rust):
        by_text.setdefault(e["text"], ([], []))[1].append(j)
    pairs, cpp_only, rust_only = [], [], []
    for text, (cs, rs) in by_text.items():
        cand = []
        for i in cs:
            for j in rs:
                (ax, ay), (bx, by) = centre(cpp[i]["rect"]), centre(rust[j]["rect"])
                cand.append(((ax - bx) ** 2 + (ay - by) ** 2, i, j))
        cand.sort()
        used_c, used_r = set(), set()
        for dist2, i, j in cand:
            if dist2 > MAX_DISTANCE ** 2:
                break
            if i in used_c or j in used_r:
                continue
            used_c.add(i)
            used_r.add(j)
            pairs.append((cpp[i], rust[j]))
        cpp_only += [cpp[i] for i in cs if i not in used_c]
        rust_only += [rust[j] for j in rs if j not in used_r]
    return pairs, cpp_only, rust_only


def delta(a, b):
    return [round(b["rect"][k] - a["rect"][k], 1) for k in range(4)]


def fmt(r):
    return "%g,%g %gx%g" % tuple(r)


def panel_anchor(a, anchors):
    """The matched panel tab `a` sits under: in the same column (the tab's
    left edge to the column's right, taken as 300 px), nearest above. Its
    delta is how far the dock moved the whole panel, so the widget's delta
    less the tab's is what the panel itself puts differently."""
    x, y = centre(a["rect"])
    best = None
    for tab, d in anchors:
        tx, ty = tab["rect"][0], tab["rect"][1]
        if tab is a or ty > a["rect"][1] or not (tx - 2 <= x <= tx + 300):
            continue
        if best is None or ty > best[0]["rect"][1]:
            best = (tab, d)
    return best


def scene_report(name, cpp_doc, rust_doc, tolerance):
    cpp, rust = entries(cpp_doc, "cpp"), entries(rust_doc, "rust")
    pairs, cpp_only, rust_only = match(cpp, rust)
    anchors = [(a, delta(a, b)) for a, b in pairs if a["what"].startswith("QTabBar::tab")]
    off = []
    for a, b in pairs:
        d = delta(a, b)
        if max(abs(v) for v in d) > tolerance:
            rel = None
            anchor = panel_anchor(a, anchors)
            if anchor is not None:
                rel = [round(d[0] - anchor[1][0], 1), round(d[1] - anchor[1][1], 1)]
            off.append({"text": a["text"], "cpp": a, "rust": b, "delta": d, "in_panel": rel,
                        "panel": anchor[0]["text"] if anchor else None})
    off.sort(key=lambda o: (o["cpp"]["rect"][1], o["cpp"]["rect"][0]))
    return {"scene": name, "cpp_scale": cpp_doc.get("scale"), "rust_scale": rust_doc.get("scale"),
            "cpp_size": cpp_doc.get("size"), "rust_size": rust_doc.get("size"),
            "matched": len(pairs), "within": len(pairs) - len(off), "off": off,
            "cpp_only": cpp_only, "rust_only": rust_only}


def common_shifts(off):
    """The deltas several widgets share: one cause (a header, a margin)
    moves everything under it."""
    counts = {}
    for o in off:
        key = tuple(o["delta"])
        counts[key] = counts.get(key, 0) + 1
    return sorted(((n, k) for k, n in counts.items() if n > 1), reverse=True)[:8]


def markdown(reports, tolerance):
    lines = ["# Main window widget geometry, C++ vs Rust", "",
             "Generated by `tools/visual/geometry/compare.py`; rectangles are x,y WxH in "
             "device-independent pixels from the window's inside top-left. Delta = Rust - C++. "
             "A widget is off when any delta is over %g px." % tolerance, "",
             "| Scene | Matched | Within %g px | Off | C++ only | Rust only |" % tolerance,
             "|---|---:|---:|---:|---:|---:|"]
    for r in reports:
        lines.append("| %s | %d | %d | %d | %d | %d |" % (r["scene"], r["matched"], r["within"], len(r["off"]),
                                                          len(r["cpp_only"]), len(r["rust_only"])))
    for r in reports:
        lines += ["", "## " + r["scene"], "",
                  "Window: C++ %s at %s, Rust %s at %s." % (r["cpp_size"], r["cpp_scale"], r["rust_size"],
                                                            r["rust_scale"])]
        shifts = common_shifts(r["off"])
        if shifts:
            lines += ["", "Shared deltas (dx, dy, dw, dh: widgets): " +
                      "; ".join("%s: %d" % (list(k), n) for n, k in shifts) + "."]
        if r["off"]:
            lines += ["", "In panel = dx, dy less the panel tab's own (what the panel puts "
                      "differently, not the dock).", "",
                      "| Text | C++ | Rust | C++ rect | Rust rect | dx | dy | dw | dh | Panel | In panel |",
                      "|---|---|---|---|---|---:|---:|---:|---:|---|---|"]
            for o in r["off"]:
                rel = "%g, %g" % tuple(o["in_panel"]) if o["in_panel"] else ""
                lines.append("| %s | %s | %s | %s | %s | %g | %g | %g | %g | %s | %s |" % (
                    o["text"].replace("|", "\\|")[:40], o["cpp"]["what"], o["rust"]["what"],
                    fmt(o["cpp"]["rect"]), fmt(o["rust"]["rect"]), *o["delta"], o["panel"] or "", rel))
        for side in ("cpp_only", "rust_only"):
            if r[side]:
                lines += ["", "%s (%d): " % ("Only in C++" if side == "cpp_only" else "Only in Rust",
                                             len(r[side])) +
                          ", ".join("`%s` (%s %s)" % (e["text"][:30], e["what"], fmt(e["rect"]))
                                    for e in sorted(r[side], key=lambda e: (e["rect"][1], e["rect"][0])))]
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out_dir")
    ap.add_argument("--tolerance", type=float, default=1.0)
    ap.add_argument("--report")
    args = ap.parse_args()
    reports = []
    cpp_dir, rust_dir = os.path.join(args.out_dir, "cpp"), os.path.join(args.out_dir, "rust")
    for name in sorted(os.listdir(cpp_dir)):
        if not name.endswith(".json") or not os.path.exists(os.path.join(rust_dir, name)):
            continue
        r = scene_report(name[:-5], load(os.path.join(cpp_dir, name)), load(os.path.join(rust_dir, name)),
                         args.tolerance)
        reports.append(r)
        print("%s: %d matched, %d off, %d C++ only, %d Rust only" % (
            r["scene"], r["matched"], len(r["off"]), len(r["cpp_only"]), len(r["rust_only"])))
    if not reports:
        sys.exit("no scene has both dumps in " + args.out_dir)
    report = args.report or os.path.join(args.out_dir, "report.md")
    with open(report, "w", encoding="utf-8") as f:
        f.write(markdown(reports, args.tolerance))
    with open(os.path.splitext(report)[0] + ".json", "w", encoding="utf-8") as f:
        json.dump(reports, f, indent=1)
    print("report:", report)


if __name__ == "__main__":
    main()
