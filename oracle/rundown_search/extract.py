#!/usr/bin/env python3
"""Cut the search bar's functions out of the original RundownWidget.cpp.

    extract.py <casparcg-client>/src/Widgets/Rundown/RundownWidget.cpp > search_extract.inc

The bodies are copied unchanged; the oracle compiles them against stand-ins
for the rundown widgets (search_oracle.cpp).
"""
import re
import sys

NAMES = [
    "setupSearchBar",
    "showSearch",
    "hideSearch",
    "searchTextChanged",
    "navigateToSearchResult",
    "searchNext",
    "searchPrev",
]


def cut(source, name):
    match = re.search(r"^void RundownWidget::" + name + r"\(", source, re.M)
    if match is None:
        sys.exit(f"RundownWidget::{name} not found")
    start = match.start()
    brace = source.index("{", start)
    depth = 0
    for i in range(brace, len(source)):
        if source[i] == "{":
            depth += 1
        elif source[i] == "}":
            depth -= 1
            if depth == 0:
                return source[start : i + 1]
    sys.exit(f"RundownWidget::{name} has no end")


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        source = f.read()
    print("// Cut out of RundownWidget.cpp by extract.py: do not edit.")
    for name in NAMES:
        print(cut(source, name))
        print()


main()
