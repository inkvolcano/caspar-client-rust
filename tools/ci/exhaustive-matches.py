#!/usr/bin/env python3
"""Item 321: no event or effect dropped by a `_ =>` arm in the window.

Reviews kept finding events and effects that fell into a wildcard arm and
were silently dropped (F10-F12's ChannelCleared, AllowRemoteTriggering).
Clippy's `wildcard_enum_match_arm` turns such an arm into an error, but it is
a restriction lint, so it only runs where a module asks for it.

This check makes sure every module of caspar-ui and the panel crates that
matches on one of the WATCHED enums (rundown effects, on-air outputs and
events, tabs and ops outputs, bus and device events, the panels' own events)
carries

    #![deny(clippy::wildcard_enum_match_arm)]

so a new variant fails CI until someone handles it or names it as ignored.
It also requires every `#[allow(clippy::wildcard_enum_match_arm ...)]` to give
a `reason = "..."`.

Usage: python3 tools/ci/exhaustive-matches.py [--list]
Exit 1 when a module is missing the attribute or an allow has no reason.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

# Enums whose variants are things that happened or must be done: dropping one
# is a bug. (Name as written in the match arm; `egui::Event` is not one.)
WATCHED = [
    # caspar-rundown
    "Effect",
    # caspar-onair, caspar-playout
    "Output",
    "ControlEffect",
    "WindowEvent",
    # caspar-rundown-tabs
    "Out",
    "Changed",
    # caspar-ops
    "OpsEvent",
    # caspar-core bus, device manager, caspar-amcp devices
    "Event",
    "DeviceManagerEvent",
    "DeviceEvent",
    # panel crates' own events
    "LibraryEvent",
    "InspectorEvent",
    "FieldEvent",
    "RundownAction",
    "ServiceEvent",
    "ProcessAction",
    "NdiEvent",
    "PlayerEvent",
]

ATTR = "#![deny(clippy::wildcard_enum_match_arm)]"

# A line that starts a match arm's pattern on a watched enum; the arm's `=>`
# may come a few lines later (a pattern with fields spread over lines).
ARM_START = re.compile(
    r"^\s*\|?\s*(?:\w+\s*@\s*)?\(?(?P<path>(?:[A-Za-z_]\w*::)*)(?P<enum>"
    + "|".join(WATCHED)
    + r")::[A-Z]\w*\b"
)
ARM_LOOKAHEAD = 15
ALLOW = re.compile(r"#\[allow\(\s*clippy::wildcard_enum_match_arm\s*(?P<rest>[^\]]*)\]", re.S)


def sources():
    dirs = [ROOT / "crates" / "caspar-ui" / "src"]
    dirs += sorted((ROOT / "crates").glob("caspar-panel-*/src"))
    for d in dirs:
        yield from sorted(d.rglob("*.rs"))


def non_test_lines(text):
    """The file's lines up to its first top-level `#[cfg(test)]`."""
    out = []
    for line in text.splitlines():
        if line.startswith("#[cfg(test)]"):
            break
        out.append(line)
    return out


def is_arm(lines, start):
    """Whether the pattern starting on `lines[start]` reaches a `=>` (a match
    arm) before a `;` ends a statement. It may count a little more than the
    arms (an expression followed by another arm), never less."""
    for line in lines[start : start + ARM_LOOKAHEAD]:
        code = line.split("//")[0]
        if "=>" in code:
            return True
        if code.rstrip().endswith(";") or code.strip() in ("}", "},", ")", "),"):
            return False
    return False


def main():
    listing = "--list" in sys.argv
    missing = []
    no_reason = []
    covered = []
    for path in sources():
        rel = path.relative_to(ROOT).as_posix()
        if path.name.endswith("_tests.rs") or path.name == "tests.rs":
            continue
        text = path.read_text(encoding="utf-8")
        for m in ALLOW.finditer(text):
            if "reason" not in m.group("rest"):
                line = text.count("\n", 0, m.start()) + 1
                no_reason.append(f"{rel}:{line}")
        arms = []
        lines = non_test_lines(text)
        for n, line in enumerate(lines, 1):
            m = ARM_START.match(line)
            if not m or m.group("path").startswith("egui::"):
                continue
            if is_arm(lines, n - 1):
                arms.append((n, m.group("enum")))
        if not arms:
            continue
        if ATTR in text:
            covered.append(rel)
        else:
            enums = sorted({e for _, e in arms})
            missing.append(f"{rel}:{arms[0][0]} matches on {', '.join(enums)}")
    if listing:
        print("Modules under the lint:")
        for rel in covered:
            print(f"  {rel}")
    for m in missing:
        print(f"error: {m} but lacks {ATTR}")
    for m in no_reason:
        print(f"error: {m}: #[allow(clippy::wildcard_enum_match_arm)] needs a reason = \"...\"")
    if missing or no_reason:
        print(
            "\nEvery module that matches on an event or effect enum must deny "
            "wildcard arms (item 321): add the attribute and replace each `_ =>` "
            "with the variants, handled or named as ignored with a reason."
        )
        return 1
    print(f"ok: {len(covered)} modules match on event/effect enums, all under the lint")
    return 0


if __name__ == "__main__":
    sys.exit(main())
