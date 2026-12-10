#!/usr/bin/env python3
"""Compare the Qt WebEngine and Rust results of the template preview
scenarios (item 222).

    compare.py QT_DIR RUST_DIR [REPORT_DIR]

Per scenario: the scripts the panel ran and the calls the template saw must
be equal, and so must the template's body markup once it has handled them.
Pictures are compared pixel by pixel: a pixel differs when a channel is more
than 48 away from every pixel within one pixel of it in the other picture
(glyph edges are anti-aliased and placed by Skia in one and Cairo in the
other); a shot fails when more than 0.5 % of its pixels differ. Marks a few
pixels wide (an overlay scroll bar) stay under that: look at the report. With
REPORT_DIR, a Qt | Rust | difference picture is written for every shot.
Exit status 1 when anything fails.
"""
import json
import os
import sys

from PIL import Image, ImageChops, ImageFilter

# Shots where the engines are known to draw differently, and why. They are
# reported, not failed. See docs/visual/template-preview.md.
KNOWN = {
    ("library-grid", "fit"): "WebKit paints a body background image only over the viewport's size before the fit's scale",
    ("rundown-grid-720", "fit"): "WebKit paints a body background image only over the viewport's size before the fit's scale",
}

CHANNEL = 48
LIMIT = 0.005


def load(folder, name):
    with open(os.path.join(folder, name), encoding="utf-8") as f:
        return json.load(f)


def outside(a, b):
    """Pixels of a with a channel more than CHANNEL outside what b has within
    one pixel: a glyph edge that one engine puts a pixel over is not counted,
    a mark that is in one picture and not the other is."""
    low = ImageChops.subtract(b.filter(ImageFilter.MinFilter(3)), a)
    high = ImageChops.subtract(a, b.filter(ImageFilter.MaxFilter(3)))
    worst = ImageChops.lighter(low, high).convert("RGB")
    bands = [band.point(lambda v: 255 if v > CHANNEL else 0) for band in worst.split()]
    return ImageChops.lighter(ImageChops.lighter(bands[0], bands[1]), bands[2])


def picture(qt_path, rs_path, report):
    qt = Image.open(qt_path).convert("RGB")
    rs = Image.open(rs_path).convert("RGB")
    if qt.size != rs.size:
        return 1.0
    mask = ImageChops.lighter(outside(qt, rs), outside(rs, qt))
    differing = mask.histogram()[255]
    if report:
        w, h = qt.size
        sheet = Image.new("RGB", (w * 3 + 8, h), (255, 0, 255))
        sheet.paste(qt, (0, 0))
        sheet.paste(rs, (w + 4, 0))
        sheet.paste(Image.merge("RGB", (mask, mask, mask)), (2 * w + 8, 0))
        sheet.save(os.path.join(report, os.path.basename(qt_path)))
    return differing / float(qt.size[0] * qt.size[1])


def main():
    qt_dir, rs_dir = sys.argv[1], sys.argv[2]
    report = sys.argv[3] if len(sys.argv) > 3 else None
    if report:
        os.makedirs(report, exist_ok=True)
    failed = 0
    names = sorted(n for n in os.listdir(qt_dir) if n.endswith(".json"))
    for name in names:
        qt = load(qt_dir, name)
        if not os.path.exists(os.path.join(rs_dir, name)):
            print(f"FAIL {qt['scenario']}: no Rust result")
            failed += 1
            continue
        rs = load(rs_dir, name)
        problems = []
        for key, what in (("scripts", "scripts run"),):
            if qt[key] != rs[key]:
                problems.append(f"{what} differ:\n  Qt:   {json.dumps(qt[key])}\n  Rust: {json.dumps(rs[key])}")
        for key, what in (("calls", "template calls"), ("html", "page markup")):
            a, b = (qt.get("page") or {}).get(key), (rs.get("page") or {}).get(key)
            if a != b:
                problems.append(f"{what} differ:\n  Qt:   {json.dumps(a)}\n  Rust: {json.dumps(b)}")
        shots = []
        for shot in qt["shots"]:
            file = f"{qt['scenario']}-{shot}.png"
            share = picture(os.path.join(qt_dir, file), os.path.join(rs_dir, file), report)
            shots.append(f"{shot} {share * 100:.2f}%")
            if share > LIMIT and (qt["scenario"], shot) in KNOWN:
                shots[-1] += " known: " + KNOWN[(qt["scenario"], shot)]
            elif share > LIMIT:
                problems.append(f"picture {shot}: {share * 100:.2f}% of pixels differ")
        status = "FAIL" if problems else "ok  "
        print(f"{status} {qt['scenario']} ({', '.join(shots) or 'no shots'})")
        for problem in problems:
            print("     " + problem)
        failed += bool(problems)
    print(f"{len(names) - failed} of {len(names)} scenarios match")
    return 1 if failed or not names else 0


if __name__ == "__main__":
    sys.exit(main())
