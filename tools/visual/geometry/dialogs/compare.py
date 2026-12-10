#!/usr/bin/env python3
"""Matches the C++ and Rust widget rects of each dialog and reports every
rect that is off by more than the tolerance (item 408).

    compare.py <cpp-dir> <rust-dir> [--out report.md] [--json out.json] [--tol 1]

Each directory holds one <scene>.jsonl per dialog view, written by
tools/visual/geometry/dialogs/qt_geometry.h (C++) and
caspar_common::geometry_dump (Rust). The first line is the dialog
({"dialog", "w", "h"}); each other line is one widget: kind, text, the
label naming it ("for") and its rect x, y, w, h in the dialog's client
area, in device-independent pixels.

Widgets are matched by kind and text, then by the label naming them (fields
show their value as text, which may differ), then by text alone across the
kinds egui and Qt draw differently (a selectable row is a button in egui, a
list row in Qt). Pairs are taken in reading order. For labels, check boxes
and radio buttons the C++ side gives the box the text is drawn in (tx..th),
which is what egui's rect is: a QLabel in a layout is often wider than its
text. Exit status 0 always: the report is the result.
"""
import argparse
import json
import os
import sys

MATCHED = {"button", "check", "radio", "label", "input", "combo", "tab",
           "row", "header", "slider", "progress", "image", "list"}
# Kinds whose rect is the box their text is drawn in.
TEXT_KINDS = {"label", "check", "radio"}
# How far Qt's and egui's text measures differ (docs/visual/text.md).
TEXT_SLACK = 2.0
# Kinds Qt and egui may give the same visible thing.
LOOSE = [{"button", "row", "tab", "label", "check", "radio"}, {"list", "input"}]


def load(path):
    head, items = None, []
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            if "dialog" in obj:
                head = obj
            elif obj.get("kind") in MATCHED:
                items.append(obj)
    items.sort(key=lambda o: (round(o["y"]), round(o["x"])))
    return head, items


def box(o, side):
    if side == "cpp" and o["kind"] in ("label", "check", "radio") and "tx" in o:
        return (o["tx"], o["ty"], o["tw"], o["th"])
    return (o["x"], o["y"], o["w"], o["h"])


def key_text(o):
    return " ".join(str(o.get("text", "")).split()).rstrip(":").strip().lower()


def pair(cpp, rust):
    """Pairs of (cpp, rust) and the leftovers of each side."""
    left_c, left_r = list(cpp), list(rust)
    pairs = []

    def take(keyfn_c, keyfn_r):
        nonlocal left_c, left_r
        buckets = {}
        for r in left_r:
            k = keyfn_r(r)
            if k is not None:
                buckets.setdefault(k, []).append(r)
        still_c = []
        used = set()
        for c in left_c:
            k = keyfn_c(c)
            if k is not None and buckets.get(k):
                r = buckets[k].pop(0)
                pairs.append((c, r))
                used.add(id(r))
            else:
                still_c.append(c)
        left_c = still_c
        left_r = [r for r in left_r if id(r) not in used]

    def exact(o):
        t = key_text(o)
        return (o["kind"], t) if t else None

    def named(o):
        f = " ".join(str(o.get("for", "")).split()).rstrip(":").strip().lower()
        return (o["kind"], f) if f else None

    take(exact, exact)
    take(named, named)

    # Nothing to tell them apart by (pictures, unnamed fields): by kind, in
    # reading order.
    def nth(items):
        seen = {}
        keys = {}
        for o in items:
            if key_text(o) or str(o.get("for", "")).strip():
                continue
            n = seen.get(o["kind"], 0)
            seen[o["kind"]] = n + 1
            keys[id(o)] = (o["kind"], "#%d" % n)
        return keys
    kc, kr = nth(left_c), nth(left_r)
    take(lambda o: kc.get(id(o)), lambda o: kr.get(id(o)))
    for group in LOOSE:
        def loose(o, group=group):
            t = key_text(o)
            return (tuple(sorted(group)), t) if t and o["kind"] in group else None
        take(loose, loose)
    return pairs, left_c, left_r


def scenes(cpp_dir, rust_dir):
    names = sorted({f[:-6] for f in os.listdir(cpp_dir) if f.endswith(".jsonl")} |
                   {f[:-6] for f in os.listdir(rust_dir) if f.endswith(".jsonl")
                    and os.path.exists(os.path.join(cpp_dir, f))})
    return names


def compare(cpp_dir, rust_dir, tol, allow_icons=False):
    result = []
    for name in scenes(cpp_dir, rust_dir):
        cp, rp = os.path.join(cpp_dir, name + ".jsonl"), os.path.join(rust_dir, name + ".jsonl")
        if not os.path.exists(rp):
            result.append({"scene": name, "missing": "rust"})
            continue
        chead, citems = load(cp)
        rhead, ritems = load(rp)
        pairs, only_c, only_r = pair(citems, ritems)
        off = []
        iconed = []
        for c, r in pairs:
            cb, rb = box(c, "cpp"), box(r, "rust")
            d = [round(rb[i] - cb[i], 1) for i in range(4)]
            if c["kind"] in TEXT_KINDS:
                # Text boxes: Qt's line is a pixel or two higher than egui's
                # (docs/visual/text.md), so compare where the text's middle
                # is, and its width within the text-measure slack.
                d[1] = round((rb[1] + rb[3] / 2) - (cb[1] + cb[3] / 2), 1)
                dh = d[3]
                d[3] = 0.0 if abs(dh) <= TEXT_SLACK else dh
                if abs(d[2]) <= TEXT_SLACK:
                    d[2] = 0.0
                    if c["kind"] == "label" and abs(d[0]) <= TEXT_SLACK:
                        d[0] = 0.0  # a right-aligned label moves with its width
            if max(abs(v) for v in d) > tol:
                if c.get("icon") and allow_icons and abs(d[1]) <= tol and abs(d[3]) <= tol:
                    # Qt draws a standard icon beside the text (Linux only,
                    # item 362): wider, and the row shifts. Listed apart,
                    # only with --allow-icons: the harnesses turn the icons
                    # off by default, so x and width are compared too.
                    iconed.append(c.get("text", ""))
                    continue
                off.append({"kind": c["kind"], "text": c.get("text") or c.get("for") or c.get("name", ""),
                            "cpp": cb, "rust": [round(v, 1) for v in rb], "d": d,
                            "cls": c.get("cls"), "name": c.get("name", "")})
        result.append({
            "scene": name,
            "size": {"cpp": [chead["w"], chead["h"]], "rust": [round(rhead["w"]), round(rhead["h"])]},
            "matched": len(pairs), "off": off, "iconed": iconed,
            "only_cpp": [{"kind": o["kind"], "text": o.get("text") or o.get("for", ""), "cls": o.get("cls"),
                          "name": o.get("name", ""), "rect": box(o, "cpp")} for o in only_c],
            "only_rust": [{"kind": o["kind"], "text": o.get("text") or o.get("for", ""), "cls": o.get("cls"),
                           "rect": [round(v, 1) for v in box(o, "rust")]} for o in only_r],
        })
    return result


def fmt_rect(r):
    return "%g,%g %gx%g" % tuple(r)


def report(result, tol, title):
    lines = [f"# {title}", "",
             f"Rects off by more than {tol} px (x, y, w, h deltas are Rust minus C++). For",
             "labels, check boxes and radio buttons the box is the one the text is drawn in,",
             f"dy compares the text's middle, and widths and heights within {TEXT_SLACK:g} px count",
             "as equal (Qt and egui measure text that differently, docs/visual/text.md).", "",
             "| Dialog | C++ size | Rust size | Matched | Off > %g px | Only C++ | Only Rust |" % tol,
             "|---|---|---|---|---|---|---|"]
    for s in result:
        if "missing" in s:
            lines.append(f"| {s['scene']} | | | missing on the {s['missing']} side | | | |")
            continue
        lines.append("| %s | %dx%d | %dx%d | %d | %d | %d | %d |" % (
            s["scene"], *s["size"]["cpp"], *s["size"]["rust"], s["matched"], len(s["off"]),
            len(s["only_cpp"]), len(s["only_rust"])))
    for s in result:
        if "missing" in s or not (s["off"] or s["only_cpp"] or s["only_rust"] or s["iconed"]) and s["size"]["cpp"] == s["size"]["rust"]:
            continue
        lines += ["", f"## {s['scene']}", ""]
        if s["size"]["cpp"] != s["size"]["rust"]:
            lines.append("Dialog %dx%d in C++, %dx%d in Rust." % (*s["size"]["cpp"], *s["size"]["rust"]))
            lines.append("")
        if s["off"]:
            lines += ["| Kind | Text | C++ | Rust | dx dy dw dh |", "|---|---|---|---|---|"]
            for o in s["off"]:
                lines.append("| %s | %s | %s | %s | %s |" % (
                    o["kind"], str(o["text"])[:40].replace("|", "/"), fmt_rect(o["cpp"]), fmt_rect(o["rust"]),
                    " ".join("%+g" % v for v in o["d"])))
        if s["iconed"]:
            lines += ["", "Wider in C++ by its button icon (Linux, item 362): " + ", ".join(s["iconed"])]
        if s["only_cpp"]:
            lines += ["", "Only in C++: " + "; ".join(
                "%s \"%s\" %s" % (o["kind"], str(o["text"])[:30], fmt_rect(o["rect"])) for o in s["only_cpp"][:40])]
        if s["only_rust"]:
            lines += ["", "Only in Rust: " + "; ".join(
                "%s \"%s\" %s" % (o["kind"], str(o["text"])[:30], fmt_rect(o["rect"])) for o in s["only_rust"][:40])]
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cpp")
    ap.add_argument("rust")
    ap.add_argument("--out")
    ap.add_argument("--json")
    ap.add_argument("--tol", type=float, default=1.0)
    ap.add_argument("--title", default="Dialog geometry, C++ vs Rust")
    ap.add_argument("--allow-icons", action="store_true",
                    help="excuse buttons wider only by Qt's Linux button icon (a C++ run with VISUAL_BUTTON_ICONS=1)")
    a = ap.parse_args()
    result = compare(a.cpp, a.rust, a.tol, a.allow_icons)
    text = report(result, a.tol, a.title)
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            f.write(text)
    else:
        sys.stdout.write(text)
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(result, f, indent=1)


if __name__ == "__main__":
    main()
