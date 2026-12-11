#!/usr/bin/env python3
"""Writes crates/caspar-widgets/src/image_data.rs from the C++ client's images.

Usage: tools/widget-images.py <casparcg-client checkout>  (needs Pillow)
"""
import pathlib
import sys

from PIL import Image

IMAGES = [
    ("ArrowUp", "ARROW_UP"),
    ("ArrowUpDisabled", "ARROW_UP_DISABLED"),
    ("ArrowDown", "ARROW_DOWN"),
    ("ArrowDownDisabled", "ARROW_DOWN_DISABLED"),
    ("CheckboxChecked", "CHECKBOX_CHECKED"),
]


def main() -> None:
    client = pathlib.Path(sys.argv[1])
    out = pathlib.Path(__file__).resolve().parent.parent / "crates/caspar-widgets/src/image_data.rs"
    lines = [
        "//! Pixels of the original's `src/Widgets/Images` the style sheets use for",
        "//! spin box arrows, the combo box chevron and the check box tick, as",
        "//! unpremultiplied RGBA rows. Generated from the PNGs at the commit in",
        "//! `tests/visual/inspector/ORIGINAL_COMMIT`; regenerate with",
        "//! `tools/widget-images.py <casparcg-client>`.",
        "",
    ]
    for name, const in IMAGES:
        im = Image.open(client / "src/Widgets/Images" / f"{name}.png").convert("RGBA")
        w, h = im.size
        lines.append(f"/// `{name}.png`, {w} x {h}.")
        lines.append(f"pub const {const}: ([usize; 2], [u8; {w * h * 4}]) = ([{w}, {h}], [")
        for y in range(h):
            row = " ".join(f"{v}," for x in range(w) for v in im.getpixel((x, y)))
            lines.append(f"    {row}")
        lines.append("]);")
        lines.append("")
    out.write_text("\n".join(lines[:-1]) + "\n")


if __name__ == "__main__":
    main()
