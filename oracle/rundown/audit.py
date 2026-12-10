#!/usr/bin/env python3
"""Checks that the generated rundown corpus covers every property the original
reads.

    python3 oracle/rundown/audit.py <casparcg-client> [<compat dir>]

For each command class it collects the element names its readProperties (and
the readProperties it calls: AbstractCommand, TransformData) asks Boost for,
and the wrapper names RundownTreeBaseWidget reads. Each must appear as an
element in that type's generated file. Names the original still reads but no
longer writes (older files) must appear in one of the hand-edited inputs.
Exits 1 and lists what is missing otherwise.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

# RundownItemFactory: item type -> command class (as commands_oracle has it).
def type_classes(oracle_src):
    result = {}
    for line in oracle_src.splitlines():
        m = re.search(r'if \(type == (?:Rundown::(\w+)|"(\w+)")\).*?return new (\w+)\(\)', line)
        if m:
            result[m.group(1) or m.group(2)] = m.group(3)
    return result


def body(src, signature):
    """The text of the function whose definition starts with signature."""
    at = src.find(signature)
    if at < 0:
        return ""
    start = src.find("{", at)
    depth = 0
    for i in range(start, len(src)):
        if src[i] == "{":
            depth += 1
        elif src[i] == "}":
            depth -= 1
            if depth == 0:
                return src[start:i]
    return ""


def keys_of(text):
    """Element names asked of a ptree (not default values that are strings)."""
    return set(re.findall(r'(?:get|count|get_child|get_optional)(?:<[^>]*>)?\(L"([A-Za-z_]+)"', text))


def main():
    client = pathlib.Path(sys.argv[1])
    compat = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "crates/caspar-commands/tests/compat"
    commands = client / "src/Core/Commands"
    oracle_src = (ROOT / "oracle/commands/commands_oracle.cpp").read_text()
    mapping = type_classes(oracle_src)

    base = keys_of(body((commands / "AbstractCommand.cpp").read_text(), "void AbstractCommand::readProperties"))
    transform = keys_of(body((commands / "TransformData.cpp").read_text(), "void TransformData::readProperties"))
    wrapper_src = (client / "src/Widgets/Rundown/RundownTreeBaseWidget.cpp").read_text()
    wrapper = {"type", "devicename", "label", "name", "color"}
    movie_wrapper = keys_of(body((client / "src/Widgets/Rundown/RundownMovieWidget.cpp").read_text(),
                                "void RundownMovieWidget::readProperties"))

    # Names the original reads but no longer writes (older files): enough that
    # one hand-edited input in edited/ carries each.
    written = set()
    for path in commands.glob("*.cpp"):
        written |= set(re.findall(r'write(?:TextElement|StartElement)\("([A-Za-z_]+)"', path.read_text()))
    edited_inputs = set()
    for path in (compat / "edited").glob("*.xml"):
        if not path.name.endswith(".saved.xml"):
            edited_inputs |= set(re.findall(r"<([A-Za-z_]+)>", path.read_text(encoding="utf-8", errors="replace")))

    missing = []
    legacy = set()
    total = 0
    for item_type, cls in sorted(mapping.items()):
        file = {"CustomCommand": "CustomCommand.cpp", "PlayoutCommand": "PlayoutCommand.cpp",
                "ShellCommand": "ShellCommand.cpp"}.get(cls, cls + ".cpp")
        src = (commands / file).read_text()
        own = body(src, f"void {cls}::readProperties")
        keys = keys_of(own) | base
        if "m_transform.readProperties" in own:
            keys |= transform
        keys |= wrapper if item_type != "GROUP" else {"type", "label", "color", "expanded", "items"}
        if item_type == "MOVIE":
            keys |= movie_wrapper
        seen = set()
        path = compat / "rundowns/types" / f"{item_type}.xml"
        if path.exists():
            seen |= set(re.findall(r"<([A-Za-z_]+)>", path.read_text(encoding="utf-8")))
        for key in sorted(keys):
            total += 1
            if key not in written and key not in wrapper | movie_wrapper | {"expanded", "items"}:
                legacy.add(key)
                if key in edited_inputs:
                    continue
            if key not in seen:
                missing.append(f"{item_type} ({cls}): {key}")

    print(f"{len(mapping)} item types, {total} (type, property) pairs, {len(missing)} not covered")
    print(f"read but no longer written (covered by edited/ inputs): {', '.join(sorted(legacy))}")
    for m in missing:
        print("  missing", m)
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
