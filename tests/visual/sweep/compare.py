#!/usr/bin/env python3
"""Compare the sweep's C++ and Rust pictures (sweep.py calls this; run it
alone to compare again): `compare.py OUT_DIR`.

For every OUT_DIR/cpp/<theme>@<scale>/<shot>.png with a Rust twin it writes
OUT_DIR/compare/<theme>@<scale>/<shot>.png (C++ | Rust | difference: pixels
that differ by more than THRESHOLD in any channel in magenta over a faded
C++ picture; a size difference shows as grey padding, counted as differing)
and a row of OUT_DIR/summary.md / summary.json:

- differ: share of pixels that differ;
- size: both pictures' sizes when they are not the same (a dialog or panel
  that is larger or smaller);
- offset: for dialogs, where the Rust one sits against the C++ one, in
  logical pixels (Qt centres dialogs on the main window);
- sharpness (at scales above 100 %): how much sharper each client got from
  100 % to this scale, Rust over C++: (Rust edge energy here / Rust at 100 %)
  / (C++ here / C++ at 100 %). Content differences cancel out; well below 1
  means Rust drew something small and scaled it up (blurry) where Qt drew it
  sharp at the new scale; flagged under 0.85.

Needs Pillow (python3-pil).
"""
import json
import os
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageStat

THRESHOLD = 24
LABEL_H = 22
PAD = (128, 128, 128)
BLURRY = 0.85
# Side-by-side sheets are scaled down to this width at most, so a 250 %
# window still opens comfortably.
SHEET_WIDTH = 2400


def pad(img, size):
    if img.size == size:
        return img
    out = Image.new("RGB", size, PAD)
    out.paste(img, (0, 0))
    return out


def diff(a, b):
    """The difference picture and the share of pixels that differ."""
    d = ImageChops.difference(a, b)
    r, g, bl = d.point(lambda v: 255 if v > THRESHOLD else 0).split()
    mask = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    faded = Image.blend(a, Image.new("RGB", a.size, "white"), 0.75)
    out = Image.composite(Image.new("RGB", a.size, (255, 0, 255)), faded, mask)
    share = mask.histogram()[255] / float(a.size[0] * a.size[1])
    return out, share


def sharpness(img):
    """Mean edge strength of the grey picture."""
    edges = img.convert("L").filter(ImageFilter.FIND_EDGES)
    return ImageStat.Stat(edges).mean[0]


def sheet(a, b, d, share):
    w, h = a.size
    out = Image.new("RGB", (w * 3, h + LABEL_H), "white")
    draw = ImageDraw.Draw(out)
    for i, (label, img) in enumerate([("C++ client", a), ("Rust client", b),
                                      ("difference (%.1f%% of pixels)" % (share * 100), d)]):
        out.paste(img, (i * w, LABEL_H))
        draw.text((i * w + 6, 4), label, fill="black")
    if out.size[0] > SHEET_WIDTH:
        f = SHEET_WIDTH / float(out.size[0])
        out = out.resize((SHEET_WIDTH, int(out.size[1] * f)), Image.LANCZOS)
    return out


def meta(path):
    try:
        with open(path[:-4] + ".json", encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


def compare_one(cpp_png, rust_png, out_png, scale):
    a = Image.open(cpp_png).convert("RGB")
    b = Image.open(rust_png).convert("RGB")
    size = (max(a.size[0], b.size[0]), max(a.size[1], b.size[1]))
    pa, pb = pad(a, size), pad(b, size)
    d, share = diff(pa, pb)
    sharp_a, sharp_b = sharpness(a), sharpness(b)
    os.makedirs(os.path.dirname(out_png), exist_ok=True)
    sheet(pa, pb, d, share).save(out_png, optimize=True)
    ma, mb = meta(cpp_png), meta(rust_png)
    row = {"differ": round(share * 100, 1),
           "cpp_size": list(a.size), "rust_size": list(b.size),
           "cpp_edges": round(sharp_a, 3), "rust_edges": round(sharp_b, 3),
           "notes": [n for n in (ma.get("note"), mb.get("note")) if n]}
    ra, rb, wa, wb = ma.get("rect"), mb.get("rect"), ma.get("window"), mb.get("window")
    if ra and rb and wa and wb and (ra != wa or rb != wb):
        # Dialog origins against their main windows, in logical pixels.
        row["offset"] = [round(((rb[0] - wb[0]) - (ra[0] - wa[0])) / scale),
                         round(((rb[1] - wb[1]) - (ra[1] - wa[1])) / scale)]
    return row


def compare_tree(out, wanted=None):
    rows = []
    cpp_root = os.path.join(out, "cpp")
    if not os.path.isdir(cpp_root):
        return rows
    for run in sorted(os.listdir(cpp_root)):
        theme, _, scale = run.partition("@")
        for name in sorted(os.listdir(os.path.join(cpp_root, run))):
            if not name.endswith(".png"):
                continue
            shot = name[:-4]
            if wanted is not None and shot not in wanted:
                continue
            rust_png = os.path.join(out, "rust", run, name)
            row = {"shot": shot, "theme": theme, "scale": scale}
            if not os.path.exists(rust_png):
                row["notes"] = ["no Rust picture"]
                rows.append(row)
                continue
            row.update(compare_one(os.path.join(cpp_root, run, name), rust_png,
                                   os.path.join(out, "compare", run, name), float(scale or 1)))
            row["picture"] = os.path.join("compare", run, name)
            rows.append(row)
    return rows


def flags(row):
    out = list(row.get("notes", []))
    if row.get("cpp_size") and row["cpp_size"] != row.get("rust_size"):
        out.append("size C++ %dx%d, Rust %dx%d" % tuple(row["cpp_size"] + row["rust_size"]))
    if row.get("offset") and row["offset"] != [0, 0]:
        out.append("moved %+d,%+d" % tuple(row["offset"]))
    if row.get("sharpness") is not None and row["sharpness"] < BLURRY:
        out.append("blurry? sharpness %.2f" % row["sharpness"])
    return out


def add_sharpness(rows):
    base = {(r["shot"], r["theme"]): r for r in rows if float(r["scale"] or 1) == 1 and r.get("cpp_edges")}
    for r in rows:
        b = base.get((r["shot"], r["theme"]))
        if r is b or not b or not r.get("cpp_edges") or not b.get("rust_edges"):
            continue
        r["sharpness"] = round((r["rust_edges"] / b["rust_edges"]) / (r["cpp_edges"] / b["cpp_edges"]), 2)


def write_summary(out, rows, problems=()):
    add_sharpness(rows)
    rows = sorted(rows, key=lambda r: (r["shot"], r["theme"], float(r["scale"] or 1)))
    with open(os.path.join(out, "summary.json"), "w", encoding="utf-8") as f:
        json.dump({"rows": rows, "problems": list(problems)}, f, indent=1)
    lines = ["# Visual sweep: C++ vs Rust", "",
             "Made by tests/visual/sweep/sweep.py. *differ* is the share of pixels that differ; "
             "*sharpness* is how much sharper Rust got from 100 %% than C++ did (under %.2f may be blurry)." % BLURRY, "",
             "| Shot | Theme | Scale | Differ % | Sharpness | Flags |",
             "|---|---|---|---|---|---|"]
    for r in rows:
        link = "[%s](%s)" % (r["shot"], r["picture"]) if r.get("picture") else r["shot"]
        lines.append("| %s | %s | %s %% | %s | %s | %s |" % (
            link, r["theme"], fmt_scale(r["scale"]),
            "%.1f" % r["differ"] if "differ" in r else "",
            "%.2f" % r["sharpness"] if r.get("sharpness") is not None else "",
            "; ".join(flags(r))))
    if problems:
        lines += ["", "## Steps that failed", ""] + ["- %s" % p for p in problems]
    with open(os.path.join(out, "summary.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


def fmt_scale(scale):
    return "%g" % (float(scale or 1) * 100)


if __name__ == "__main__":
    target = sys.argv[1]
    write_summary(target, compare_tree(target))
    print(os.path.join(target, "summary.md"))
