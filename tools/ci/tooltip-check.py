#!/usr/bin/env python3
"""Fails when a crate shows a tooltip with egui's own calls (item 402).

    python3 -I tools/ci/tooltip-check.py

Every tooltip goes through caspar_common::tool_tip::QtToolTip (qt_tooltip,
qt_tooltip_rich, qt_tooltip_ui). egui's on_hover_text and on_hover_ui show
nothing on a disabled widget, whereas Qt shows a disabled widget's tooltip,
and they draw egui's look and place the tip by the widget instead of under
the pointer. See docs/parity/tooltips.md.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BANNED = re.compile(
    r"\.(on_hover_text|on_hover_text_at_pointer|on_hover_ui|on_hover_ui_at_pointer|"
    r"on_disabled_hover_text|on_disabled_hover_ui)\s*\("
)
# The one module allowed to talk to egui's tooltip machinery.
ALLOWED = {os.path.join("crates", "caspar-common", "src", "tool_tip.rs")}


def main():
    bad = []
    for top in ("crates",):
        for dirpath, dirnames, files in os.walk(os.path.join(ROOT, top)):
            dirnames[:] = [d for d in dirnames if d not in ("target", "third_party")]
            for name in files:
                if not name.endswith(".rs"):
                    continue
                path = os.path.join(dirpath, name)
                rel = os.path.relpath(path, ROOT)
                if rel in ALLOWED:
                    continue
                with open(path, encoding="utf-8") as f:
                    for no, line in enumerate(f, 1):
                        code = line.split("//", 1)[0]
                        if BANNED.search(code):
                            bad.append(f"{rel}:{no}: {line.strip()}")
    for b in bad:
        print(b)
    if bad:
        print(f"\n{len(bad)} egui tooltip call(s): use caspar_common::tool_tip::QtToolTip "
              "(qt_tooltip / qt_tooltip_rich / qt_tooltip_ui) so the tip shows like Qt's.")
        return 1
    print("tooltips: every tooltip goes through caspar_common::tool_tip")
    return 0


if __name__ == "__main__":
    sys.exit(main())
